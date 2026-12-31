pub mod enzyme;
pub mod input;
pub mod model;
pub mod output;
pub mod pfind_import;
pub mod pfind_search;
pub mod uniprot;
pub mod workflow;

use model::{EvidenceAudit, Mapping, ParentDecision, PreparedBuild, Protein, Summary};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn sha256(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub fn prepare(config_path: &Path) -> Result<PreparedBuild> {
    let (config, config_provenance) = input::load_config(config_path)?;
    let (fasta, fasta_provenance) = input::read_input(&config.fasta, "fasta")?;
    let proteins = input::parse_fasta(&fasta)?;
    let mut inputs = vec![config_provenance, fasta_provenance];
    let mut rows = Vec::new();
    let mut seen_sources = BTreeSet::new();
    if config.evidence_tsv.paths().is_empty() {
        return Err("At least one normalized evidence TSV is required".into());
    }
    for path in config.evidence_tsv.paths() {
        let (data, provenance) = input::read_input(path, "normalized_evidence")?;
        if !seen_sources.insert(provenance.sha256.clone()) {
            return Err(
                "Duplicate normalized evidence input content; do not include the same source twice"
                    .into(),
            );
        }
        let parsed = input::parse_build_evidence(&data, config.schema_version)?;
        for (index, row) in parsed.into_iter().enumerate() {
            rows.push((provenance.sha256.clone(), index + 2, row));
        }
        inputs.push(provenance);
    }
    let keep = if let Some(path) = &config.reduction.keep_ids {
        let (data, provenance) = input::read_input(path, "reduction_keep_ids")?;
        inputs.push(provenance);
        input::parse_keep_ids(&data, &proteins)?
    } else {
        proteins.keys().cloned().collect()
    };
    let parents = proteins
        .keys()
        .map(|id| ParentDecision {
            parent_id: id.clone(),
            retained: keep.contains(id),
            reason: if !config.reduction.enabled {
                "reduction_disabled"
            } else if keep.contains(id) {
                "explicit_keep_list"
            } else {
                "not_in_keep_list"
            }
            .to_owned(),
        })
        .collect();
    let mut evidence = Vec::new();
    let mut boundaries = BTreeMap::<_, Vec<_>>::new();
    for (source_sha256, input_record, row) in &rows {
        let mut audit = EvidenceAudit {
            input_record: *input_record,
            parent_id: row.parent_id.clone(),
            start: row.start.clone(),
            source: row.source.clone(),
            evidence_id: row.evidence_id.clone(),
            parent_sha256: row.parent_sha256.clone(),
            peptide: row.peptide.clone(),
            entry_id: String::new(),
            status: "rejected".to_owned(),
            reason: String::new(),
            input_evidence_sha256: source_sha256.clone(),
            end: (config.schema_version == 2).then(|| row.end.clone().unwrap_or_default()),
        };
        let check = || -> std::result::Result<(usize, usize), &'static str> {
            let source = row.source.as_str();
            let from_c = matches!(source, "open_pfind_c" | "open_pfind_downstream");
            if from_c && (config.schema_version != 2 || row.end.is_none()) {
                return Err("pfind_c_requires_build_v2_and_end");
            }
            if !from_c && !["uniprot", "open_pfind", "curated"].contains(&source) {
                return Err("unsupported_source");
            }
            if row.evidence_id.trim().is_empty() {
                return Err("missing_evidence_id");
            }
            let parent = proteins.get(&row.parent_id).ok_or("unknown_parent_id")?;
            if row.parent_sha256.len() != 64
                || !row.parent_sha256.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("invalid_parent_sha256");
            }
            if !row.parent_sha256.eq_ignore_ascii_case(&parent.sha256) {
                return Err("parent_sequence_hash_mismatch");
            }
            let start = row.start.parse::<usize>().map_err(|_| "invalid_start")?;
            if start == 0 || start > parent.sequence.len() {
                return Err("start_out_of_range");
            }
            let end = match &row.end {
                None => parent.sequence.len(),
                Some(value) => value.parse::<usize>().map_err(|_| "invalid_end")?,
            };
            if end < start || end > parent.sequence.len() {
                return Err("end_out_of_range");
            }
            match source {
                "open_pfind_c" if start != 1 || end == parent.sequence.len() => {
                    return Err("invalid_pfind_c_prefix");
                }
                "open_pfind_downstream" if start == 1 || end != parent.sequence.len() => {
                    return Err("invalid_pfind_downstream_suffix");
                }
                "open_pfind" if start == 1 && row.end.is_some() => {
                    return Err("invalid_pfind_n_suffix");
                }
                "uniprot" | "open_pfind_c" => {}
                _ if end < parent.sequence.len() => return Err("non_uniprot_interval"),
                _ => {}
            }
            if (source == "open_pfind" || from_c) && row.peptide.is_empty() {
                return Err("search_evidence_requires_peptide");
            }
            if !row.peptide.is_empty() {
                if !input::valid_sequence(&row.peptide) {
                    return Err("invalid_peptide_sequence");
                }
                let matches = match source {
                    "open_pfind_c" => parent.sequence[..end].ends_with(&row.peptide),
                    "open_pfind_downstream" => parent.sequence[..start - 1].ends_with(&row.peptide),
                    _ => parent.sequence[start - 1..end].starts_with(&row.peptide),
                };
                if !matches {
                    return Err("peptide_does_not_match_boundary");
                }
            }
            if !keep.contains(&row.parent_id) {
                return Err("parent_excluded_by_reduction");
            }
            Ok((start, end))
        };
        match check() {
            Err(reason) => audit.reason = reason.to_owned(),
            Ok((start, end)) => {
                if config.schema_version == 2 {
                    audit.end = Some(end.to_string());
                }
                if start == 1 && end == proteins[&row.parent_id].sequence.len() {
                    audit.status = "already_reference_start".to_owned();
                    audit.entry_id = row.parent_id.clone();
                } else {
                    audit.status = "accepted_boundary".to_owned();
                    boundaries
                        .entry((row.parent_id.clone(), start, end))
                        .or_default()
                        .push(evidence.len());
                }
            }
        }
        evidence.push(audit);
    }

    let mut entries: Vec<Protein> = keep.iter().map(|id| proteins[id].clone()).collect();
    let mut mappings: BTreeSet<Mapping> = entries
        .iter()
        .map(|p| Mapping {
            entry_id: p.id.clone(),
            parent_id: p.id.clone(),
            start: 1,
            end: p.sequence.len(),
            kind: "reference".to_owned(),
            sequence_sha256: p.sha256.clone(),
        })
        .collect();
    let mut by_sequence: BTreeMap<String, (String, String)> = BTreeMap::new();
    for p in &entries {
        if let Some((_, sequence)) = by_sequence.get(&p.sha256) {
            if sequence != &p.sequence {
                return Err("Sequence SHA256 collision".into());
            }
        } else {
            by_sequence.insert(p.sha256.clone(), (p.id.clone(), p.sequence.clone()));
        }
    }
    let mut reused = 0;
    for ((parent_id, start, end), indices) in &boundaries {
        let parent = &proteins[parent_id];
        let sequence = &parent.sequence[*start - 1..*end];
        let digest = sha256(sequence.as_bytes());
        let entry_id = if let Some((id, existing_sequence)) = by_sequence.get(&digest) {
            if existing_sequence != sequence {
                return Err("Sequence SHA256 collision".into());
            }
            reused += 1;
            id.clone()
        } else {
            let id = format!("DBB_N_{digest}");
            if proteins.contains_key(&id) {
                return Err(format!("Generated ID collides with an input ID: {id}").into());
            }
            entries.push(Protein {
                id: id.clone(),
                header: if config.schema_version == 2 {
                    format!("{id} pTermini search interval; sources=entries.tsv")
                } else {
                    format!("{id} pTermini N-terminal search representation; sources=entries.tsv")
                },
                sequence: sequence.to_owned(),
                sha256: digest.clone(),
            });
            by_sequence.insert(digest.clone(), (id.clone(), sequence.to_owned()));
            id
        };
        mappings.insert(Mapping {
            entry_id: entry_id.clone(),
            parent_id: parent_id.clone(),
            start: *start,
            end: *end,
            kind: if *end == parent.sequence.len() {
                "n_terminal_boundary".to_owned()
            } else if indices
                .iter()
                .any(|&index| evidence[index].source == "open_pfind_c")
            {
                "c_terminal_boundary".to_owned()
            } else {
                "chain_interval".to_owned()
            },
            sequence_sha256: digest,
        });
        for &index in indices {
            evidence[index].entry_id = entry_id.clone();
        }
    }
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    evidence.sort_by(|a, b| {
        (
            &a.parent_id,
            &a.start,
            &a.end,
            &a.source,
            &a.evidence_id,
            a.input_record,
        )
            .cmp(&(
                &b.parent_id,
                &b.start,
                &b.end,
                &b.source,
                &b.evidence_id,
                b.input_record,
            ))
    });
    let rejected = evidence
        .iter()
        .filter(|row| row.status == "rejected")
        .count();
    let summary = Summary {
        input_proteins: proteins.len(),
        retained_proteins: keep.len(),
        input_evidence_rows: rows.len(),
        accepted_evidence_rows: rows.len() - rejected,
        rejected_evidence_rows: rejected,
        unique_boundaries: boundaries.len(),
        added_fasta_entries: entries.len() - keep.len(),
        reused_boundary_sequences: reused,
        target_entries: entries.len(),
        input_residues: proteins.values().map(|p| p.sequence.len()).sum(),
        output_residues: entries.iter().map(|p| p.sequence.len()).sum(),
    };
    Ok(PreparedBuild {
        config,
        entries,
        mappings: mappings.into_iter().collect(),
        evidence,
        parents,
        summary,
        inputs,
    })
}
