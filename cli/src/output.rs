use crate::model::{OutputProvenance, PreparedBuild};
use crate::{Result, sha256};
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

pub(crate) fn tsv<T: Serialize>(headers: &[&str], rows: &[T]) -> Result<Vec<u8>> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(b'\t')
        .has_headers(false)
        .from_writer(Vec::new());
    writer.write_record(headers)?;
    for row in rows {
        writer.serialize(row)?;
    }
    writer.flush()?;
    Ok(writer.into_inner().map_err(|error| error.into_error())?)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// Writes only into an exclusively created directory. The marker remains on failure.
pub fn write_build(build: &PreparedBuild, elapsed: Duration) -> Result<()> {
    let mut fasta = String::new();
    for protein in &build.entries {
        fasta.push('>');
        fasta.push_str(&protein.header);
        fasta.push('\n');
        for chunk in protein.sequence.as_bytes().chunks(80) {
            fasta.push_str(std::str::from_utf8(chunk)?);
            fasta.push('\n');
        }
    }
    let mut evidence_headers = vec![
        "input_record",
        "parent_id",
        "start",
        "source",
        "evidence_id",
        "parent_sha256",
        "peptide",
        "entry_id",
        "status",
        "reason",
        "input_evidence_sha256",
    ];
    let contract = if build.config.schema_version == 2 {
        evidence_headers.push("end");
        "normalized-interval-evidence-v2"
    } else {
        "normalized-boundary-evidence-v1"
    };
    let rejected: Vec<_> = build
        .evidence
        .iter()
        .filter(|row| row.status == "rejected")
        .collect();
    let files = vec![
        ("expanded.target.fasta", fasta.into_bytes()),
        (
            "entries.tsv",
            tsv(
                &[
                    "entry_id",
                    "parent_id",
                    "start",
                    "end",
                    "kind",
                    "sequence_sha256",
                ],
                &build.mappings,
            )?,
        ),
        ("evidence.tsv", tsv(&evidence_headers, &build.evidence)?),
        ("rejected.tsv", tsv(&evidence_headers, &rejected)?),
        (
            "parent_selection.tsv",
            tsv(&["parent_id", "retained", "reason"], &build.parents)?,
        ),
    ];
    let manifest = serde_json::json!({
        "schema_version": build.config.schema_version,
        "software": { "name": "pTermini", "version": env!("CARGO_PKG_VERSION") },
        "input_contract": contract,
        "database_role": "target_only",
        "decoys_generated": false,
        "config": build.config,
        "inputs": build.inputs,
        "summary": build.summary,
        "timing": { "prepare_elapsed_ms": elapsed.as_millis() },
        "limitations": [
            "Normalized evidence has been selected upstream; this tool does not establish its FDR or biological origin.",
            "UniProt feature coverage is limited; the pFind importer has only code-contract and synthetic validation, not native-engine-run or downstream-search validation.",
            "Input FASTA must be target-only; target status is a user input contract, not inferred from sequence headers.",
            "FASTA entry counts are not identification counts or measured search-space costs.",
            "A directory containing INCOMPLETE must not be consumed, even if manifest.json exists."
        ]
    });
    write_bundle(&build.config.out_dir, files, manifest)
}

pub(crate) fn write_bundle(
    directory: &Path,
    files: Vec<(&str, Vec<u8>)>,
    mut manifest: serde_json::Value,
) -> Result<()> {
    let outputs: Vec<_> = files
        .iter()
        .map(|(name, bytes)| OutputProvenance {
            name: (*name).to_owned(),
            sha256: sha256(bytes),
            bytes: bytes.len(),
        })
        .collect();
    manifest["outputs"] = serde_json::to_value(outputs)?;
    let manifest = serde_json::to_vec_pretty(&manifest)?;
    fs::create_dir(directory).map_err(|e| format!(
        "Cannot create new output directory {} (parent must exist; existing directories are never overwritten): {e}", directory.display()
    ))?;
    let marker = directory.join("INCOMPLETE");
    write_new(
        &marker,
        b"Build incomplete. Do not consume this directory.\n",
    )?;
    for (name, bytes) in files {
        write_new(&directory.join(name), &bytes)?;
    }
    write_new(&directory.join("manifest.json"), &manifest)?;
    fs::remove_file(marker)?;
    Ok(())
}
