use crate::model::{Config, Evidence, InputProvenance, Protein};
use crate::{Result, sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub fn load_config(path: &Path) -> Result<(Config, InputProvenance)> {
    let path = fs::canonicalize(path)
        .map_err(|e| format!("Cannot resolve config {}: {e}", path.display()))?;
    let (bytes, provenance) = read_input(&path, "config")?;
    let mut config: Config = serde_json::from_slice(&bytes)?;
    if !matches!(config.schema_version, 1 | 2) {
        return Err("Build and validate require schema_version 1 or 2".into());
    }
    if config.reduction.enabled != config.reduction.keep_ids.is_some() {
        return Err("reduction.enabled and reduction.keep_ids must be provided together; no implicit reduction rule".into());
    }
    config.resolve_paths(path.parent().ok_or("Config has no parent directory")?);
    Ok((config, provenance))
}

pub fn read_input(path: &Path, role: &str) -> Result<(Vec<u8>, InputProvenance)> {
    let data = fs::read(path).map_err(|e| format!("Cannot read {role} {}: {e}", path.display()))?;
    let provenance = InputProvenance {
        role: role.to_owned(),
        path: path.to_owned(),
        sha256: sha256(&data),
        bytes: data.len(),
    };
    Ok((data, provenance))
}

pub fn valid_sequence(sequence: &str) -> bool {
    !sequence.is_empty()
        && sequence
            .bytes()
            .all(|b| b"ACDEFGHIKLMNPQRSTVWYBXZJUO".contains(&b))
}

pub fn parse_fasta(data: &[u8]) -> Result<BTreeMap<String, Protein>> {
    let text = std::str::from_utf8(data)?.trim_start_matches('\u{feff}');
    let mut proteins = BTreeMap::new();
    let mut header: Option<String> = None;
    let mut sequence = String::new();
    fn finish(
        header: Option<String>,
        sequence: &mut String,
        proteins: &mut BTreeMap<String, Protein>,
    ) -> Result<()> {
        let Some(header) = header else {
            return Ok(());
        };
        let id = header
            .split_whitespace()
            .next()
            .ok_or("Empty FASTA ID")?
            .to_owned();
        if !valid_sequence(sequence) {
            return Err(format!(
                "Invalid or empty sequence for FASTA ID {id}; stop symbols are not silently removed"
            )
            .into());
        }
        if proteins.contains_key(&id) {
            return Err(format!("Duplicate FASTA ID: {id}").into());
        }
        let protein = Protein {
            id: id.clone(),
            header,
            sha256: sha256(sequence.as_bytes()),
            sequence: std::mem::take(sequence),
        };
        proteins.insert(id, protein);
        Ok(())
    }
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(next) = line.strip_prefix('>') {
            finish(header.take(), &mut sequence, &mut proteins)?;
            if next.trim().is_empty() {
                return Err(format!("Empty FASTA header at line {}", index + 1).into());
            }
            header = Some(next.trim().to_owned());
        } else {
            if header.is_none() {
                return Err(
                    format!("Sequence before first FASTA header at line {}", index + 1).into(),
                );
            }
            for byte in line.bytes() {
                if !byte.is_ascii_whitespace() {
                    sequence.push(char::from(byte.to_ascii_uppercase()));
                }
            }
        }
    }
    finish(header, &mut sequence, &mut proteins)?;
    if proteins.is_empty() {
        return Err("Input FASTA is empty".into());
    }
    Ok(proteins)
}

pub fn parse_evidence(data: &[u8]) -> Result<Vec<Evidence>> {
    parse_build_evidence(data, 2)
}

pub(crate) fn parse_build_evidence(data: &[u8], version: u32) -> Result<Vec<Evidence>> {
    let mut reader = csv::ReaderBuilder::new().delimiter(b'\t').from_reader(data);
    let headers = reader.headers()?.clone();
    let required = [
        "parent_id",
        "start",
        "source",
        "evidence_id",
        "parent_sha256",
    ];
    let allowed = [
        "parent_id",
        "start",
        "source",
        "evidence_id",
        "parent_sha256",
        "peptide",
    ];
    let mut seen = BTreeSet::new();
    for header in &headers {
        if !seen.insert(header.to_owned()) {
            return Err(format!("Duplicate evidence column: {header}").into());
        }
        if header == "end" {
            if version == 1 {
                return Err("Evidence with end requires build/validate schema_version 2".into());
            }
        } else if !allowed.contains(&header) {
            return Err(format!("Unsupported evidence column: {header}; expected normalized evidence, not a native search report").into());
        }
    }
    for name in required {
        if !headers.iter().any(|header| header == name) {
            return Err(format!("Missing normalized evidence column: {name}").into());
        }
    }
    reader
        .deserialize()
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(Into::into)
}

pub fn parse_keep_ids(
    data: &[u8],
    proteins: &BTreeMap<String, Protein>,
) -> Result<BTreeSet<String>> {
    let mut keep = BTreeSet::new();
    for line in std::str::from_utf8(data)?
        .trim_start_matches('\u{feff}')
        .lines()
    {
        let id = line.trim();
        if id.is_empty() || id.starts_with('#') {
            continue;
        }
        if !proteins.contains_key(id) {
            return Err(format!("Unknown FASTA ID in reduction list: {id}").into());
        }
        keep.insert(id.to_owned());
    }
    if keep.is_empty() {
        return Err("Reduction would retain zero parent proteins".into());
    }
    Ok(keep)
}
