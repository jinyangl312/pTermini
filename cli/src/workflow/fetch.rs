use super::progress;
use crate::{Result, input::parse_fasta, uniprot::header_accession};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, IsTerminal, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};

mod pool;
mod transfer;
use transfer::Failure;

const BATCH: usize = 50;
const ENDPOINT: &str = "https://rest.uniprot.org/uniprotkb/search";
const FIELDS: &str = "accession,sequence,ft_signal,ft_transit,ft_propep,ft_chain";

const MAX_RESPONSE: u64 = 16 * 1024 * 1024;
type BatchResult = std::result::Result<Vec<u8>, Failure>;
pub(super) type Request<'a> = dyn Fn(&str) -> BatchResult + Sync + 'a;

fn public_accession(id: &str) -> bool {
    let bytes = id.as_bytes();
    if !matches!(bytes.len(), 6 | 10)
        || !bytes[0].is_ascii_uppercase()
        || !bytes[1].is_ascii_digit()
        || !bytes
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
    {
        return false;
    }
    if matches!(bytes[0], b'O' | b'P' | b'Q') {
        return bytes.len() == 6 && bytes[5].is_ascii_digit();
    }
    let (blocks, _) = bytes[2..].as_chunks::<4>();
    blocks
        .iter()
        .all(|part| part[0].is_ascii_uppercase() && part[3].is_ascii_digit())
}

#[cfg(windows)]
fn system_curl() -> Result<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    let mut buffer = [0u16; 1024];
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err("Cannot locate the Windows system directory for curl.exe".into());
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..length])).join("curl.exe"))
}

#[cfg(not(windows))]
fn system_curl() -> Result<PathBuf> {
    Ok(PathBuf::from("/usr/bin/curl"))
}

pub(super) fn request(url: &str) -> BatchResult {
    let curl = system_curl().map_err(|error| Failure::Invalid(error.to_string()))?;
    let mut command = Command::new(&curl);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .env_remove("SSLKEYLOGFILE")
        .args([
            "-q",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "10",
            "--max-time",
            "60",
            "--silent",
            "--include",
            "--write-out",
            "\\n%{http_code}",
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| {
            Failure::Invalid(format!(
                "Cannot run {}: {error}; use --uniprot FILE for offline use",
                curl.display()
            ))
        })?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .expect("piped curl stdout")
        .take(MAX_RESPONSE + 1)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > MAX_RESPONSE {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Failure::Invalid(match read {
            Err(error) => format!("Cannot read curl response: {error}"),
            Ok(_) => "UniProt response exceeds 16 MiB per batch".to_owned(),
        }));
    }
    let status = child
        .wait()
        .map_err(|error| Failure::Invalid(format!("Cannot wait for curl: {error}")))?;
    if !status.success() {
        return Err(Failure::Curl(status.code().unwrap_or(-1)));
    }
    Ok(bytes)
}

#[derive(Deserialize)]
struct SearchResults {
    results: Vec<Entry>,
}

#[derive(Deserialize, Serialize)]
struct Entry {
    #[serde(rename = "primaryAccession")]
    accession: String,
    #[serde(flatten)]
    fields: BTreeMap<String, Value>,
}

fn fetch_batch(batch: &[&str], request: &Request<'_>) -> BatchResult {
    let query = batch.join("%20OR%20accession%3A");
    let url =
        format!("{ENDPOINT}?format=json&size={BATCH}&fields={FIELDS}&query=accession%3A{query}");
    let response = request(&url)?;
    let body = transfer::http_body(&response)?;
    if !body.trim_ascii_start().starts_with(b"{") {
        return Err(Failure::Invalid("Expected a UniProt JSON object".into()));
    }
    let page: SearchResults = serde_json::from_slice(body).map_err(|error| {
        Failure::Invalid(format!(
            "Invalid UniProt JSON at line {}, column {}",
            error.line(),
            error.column()
        ))
    })?;
    if page.results.len() > batch.len() {
        return Err(Failure::Invalid(
            "Too many UniProt results for batch".into(),
        ));
    }
    let mut seen = BTreeSet::new();
    let mut part = Vec::new();
    for entry in &page.results {
        let id = entry.accession.as_str();
        if !batch.contains(&id) || !seen.insert(id) {
            return Err(Failure::Invalid(
                "Unexpected or duplicate primaryAccession".into(),
            ));
        }
        if !part.is_empty() {
            part.push(b',');
        }
        serde_json::to_writer(&mut part, entry)
            .map_err(|error| Failure::Invalid(error.to_string()))?;
    }
    Ok(part)
}

pub(super) fn download(fasta: &[u8], log: &mut File, request: &Request<'_>) -> Result<Vec<u8>> {
    let proteins = parse_fasta(fasta)?;
    let mut accessions = BTreeSet::new();
    let mut skipped = 0;
    for id in proteins.keys() {
        let accession = header_accession(id).unwrap_or(id);
        if public_accession(accession) {
            accessions.insert(accession);
        } else {
            skipped += 1;
        }
    }
    if accessions.is_empty() {
        return Err("No public UniProt accessions in FASTA; supply --uniprot FILE instead".into());
    }
    if skipped != 0 {
        progress(
            log,
            &format!("Warning: {skipped} FASTA IDs are not public UniProt accessions; not queried"),
        )?;
    }
    let ids: Vec<_> = accessions.into_iter().collect();
    let mut stderr = io::stderr();
    let terminal = stderr.is_terminal();
    pool::collect(&ids, request, log, &mut stderr, terminal)
}
