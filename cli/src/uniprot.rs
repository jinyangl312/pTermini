//! Conservative UniProtKB JSON importer. Only Signal and Chain are enabled in v1.
use crate::Result;
use crate::input::{parse_fasta, read_input, valid_sequence};
use crate::model::{Evidence, Protein, explicit_value};
use crate::output::{tsv, write_bundle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ImportConfig {
    schema_version: u32,
    fasta: PathBuf,
    uniprot_json: PathBuf,
    out_dir: PathBuf,
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    feature_types: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize)]
struct FeatureAudit {
    accession: String,
    parent_id: String,
    feature_index: usize,
    feature_type: String,
    derived_start: String,
    status: String,
    reason: String,
    feature_json: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    interval: Option<IntervalAudit>,
}

#[derive(Clone, Debug, Default, Serialize)]
struct IntervalAudit {
    derived_end: Option<usize>,
    representation: &'static str,
    evidence_id: String,
}

#[derive(Debug, Serialize)]
pub struct ImportSummary {
    #[serde(skip)]
    pub enabled_feature_types: &'static [&'static str],
    pub json_entries: usize,
    pub skipped_missing_sequence: usize,
    pub supported_features: usize,
    pub ignored_features: usize,
    pub accepted_evidence_rows: usize,
    pub rejected_feature_mappings: usize,
}

fn exact_position(value: &Value) -> Option<usize> {
    if value.get("modifier")?.as_str()? != "EXACT" {
        return None;
    }
    usize::try_from(value.get("value")?.as_u64()?).ok()
}

pub(crate) const ALL_TYPES: &str = "signal,transit,propeptide,chain";

pub(crate) fn feature_names(types: &[String]) -> Result<&'static [&'static str]> {
    const FEATURES: [(&str, &str); 4] = [
        ("signal", "Signal"),
        ("transit", "Transit peptide"),
        ("propeptide", "Propeptide"),
        ("chain", "Chain"),
    ];
    static SUBSETS: LazyLock<[Vec<&str>; 1 << FEATURES.len()]> = LazyLock::new(|| {
        std::array::from_fn(|mask| {
            FEATURES
                .iter()
                .enumerate()
                .filter_map(|(index, &(_, name))| (mask & (1 << index) != 0).then_some(name))
                .collect()
        })
    });
    if types.is_empty() {
        return Err("At least one UniProt feature type is required".into());
    }
    let mut mask = 0usize;
    for kind in types {
        let Some(index) = FEATURES.iter().position(|&(key, _)| key == kind) else {
            return Err(format!("Unknown UniProt type '{kind}'; use {ALL_TYPES}").into());
        };
        if mask & (1 << index) != 0 {
            return Err(format!("Duplicate UniProt type: {kind}").into());
        }
        mask |= 1 << index;
    }
    Ok(&SUBSETS[mask])
}

pub(crate) fn header_accession(id: &str) -> Option<&str> {
    let mut fields = id.split('|');
    match (fields.next(), fields.next(), fields.next(), fields.next()) {
        (Some("sp" | "tr"), Some(accession), Some(_), None) => Some(accession),
        _ => None,
    }
}

fn by_accession(proteins: &BTreeMap<String, Protein>) -> BTreeMap<&str, Vec<&Protein>> {
    let mut index = BTreeMap::<&str, Vec<&Protein>>::new();
    for protein in proteins.values() {
        index.entry(&protein.id).or_default().push(protein);
        if let Some(accession) = header_accession(&protein.id) {
            index.entry(accession).or_default().push(protein);
        }
    }
    index
}

struct Entry<'a> {
    accession: &'a str,
    sequence: &'a str,
    features: &'a [Value],
}

struct ValidatedEntries<'a> {
    entries: Vec<Entry<'a>>,
    missing_sequence: Vec<&'a str>,
}

fn sequence_value<'a>(entry: &'a Value, accession: &str) -> Result<Option<&'a str>> {
    let sequence = match &entry["sequence"] {
        Value::Null => return Ok(None),
        Value::Object(sequence) => sequence,
        _ => return Err(format!("Invalid UniProt sequence object for {accession}").into()),
    };
    let value = match sequence.get("value") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if text.is_empty() => None,
        Some(Value::String(text)) if valid_sequence(text) => Some(text.as_str()),
        _ => return Err(format!("Invalid UniProt sequence for {accession}").into()),
    };
    if let Some(length) = sequence.get("length") {
        let length = length
            .as_u64()
            .ok_or_else(|| format!("Invalid UniProt sequence length for {accession}"))?;
        if value.is_some_and(|text| text.len() as u64 != length) {
            return Err(format!("UniProt sequence length mismatch for {accession}").into());
        }
    }
    Ok(value)
}

fn validated_entries(json: &Value) -> Result<ValidatedEntries<'_>> {
    let entries = if let Some(results) = json.get("results") {
        results
            .as_array()
            .ok_or("UniProt results must be an array")?
            .as_slice()
    } else if json.get("primaryAccession").is_some() {
        std::slice::from_ref(json)
    } else {
        return Err("Expected one UniProtKB JSON entry or a results array".into());
    };
    if entries.is_empty() {
        return Err("UniProt JSON contains no entries".into());
    }
    let mut seen_accessions = BTreeSet::new();
    let mut validated = Vec::with_capacity(entries.len());
    let mut missing_sequence = Vec::new();
    for entry in entries {
        let accession = entry["primaryAccession"]
            .as_str()
            .ok_or("Missing primaryAccession")?;
        if accession.is_empty() || !seen_accessions.insert(accession) {
            return Err("Empty or duplicate primaryAccession in UniProt snapshot".into());
        }
        let sequence = sequence_value(entry, accession)?;
        let features: &[Value] = match entry.get("features") {
            None => &[],
            Some(value) => value
                .as_array()
                .ok_or("UniProt features must be an array")?,
        };
        if features.iter().any(|feature| !feature["type"].is_string()) {
            return Err("Missing UniProt feature type".into());
        }
        let Some(sequence) = sequence else {
            missing_sequence.push(accession);
            continue;
        };
        validated.push(Entry {
            accession,
            sequence,
            features,
        });
    }
    if validated.is_empty() {
        let count = entries.len();
        return Err(format!("Missing UniProt sequence.value for all {count} entries").into());
    }
    Ok(ValidatedEntries {
        entries: validated,
        missing_sequence,
    })
}

pub(crate) struct Original {
    pub bytes: Vec<u8>,
    pub matched_entries: usize,
    pub matched_targets: usize,
    pub targets: usize,
}

pub(crate) fn original_fasta(snapshot: &[u8], supplied: Option<Vec<u8>>) -> Result<Original> {
    let json: Value = serde_json::from_slice(snapshot)?;
    let ValidatedEntries {
        entries,
        missing_sequence,
    } = validated_entries(&json)?;
    if let Some(fasta) = supplied {
        let proteins = parse_fasta(&fasta)?;
        let index = by_accession(&proteins);
        let mut matched = 0;
        let mut covered = BTreeSet::new();
        for entry in entries {
            if let Some(parents) = index.get(entry.accession) {
                let mut found = false;
                for parent in parents {
                    if parent.sequence == entry.sequence {
                        covered.insert(&parent.id);
                        found = true;
                    }
                }
                matched += usize::from(found);
            }
        }
        if matched == 0 {
            return Err("No UniProt accession and full sequence match the supplied FASTA".into());
        }
        return Ok(Original {
            bytes: fasta,
            matched_entries: matched,
            matched_targets: covered.len(),
            targets: proteins.len(),
        });
    }
    if let Some(accession) = missing_sequence.first() {
        return Err(format!(
            "Missing UniProt sequence.value for {accession}; cannot build a complete FASTA from JSON alone"
        )
        .into());
    }
    let mut fasta = String::new();
    for entry in &entries {
        if entry.accession.chars().any(|symbol| {
            symbol.is_whitespace() || symbol.is_control() || matches!(symbol, '>' | '|')
        }) {
            return Err("Invalid primaryAccession for a FASTA ID".into());
        }
        fasta.push('>');
        fasta.push_str(entry.accession);
        fasta.push('\n');
        fasta.push_str(entry.sequence);
        fasta.push('\n');
    }
    Ok(Original {
        bytes: fasta.into_bytes(),
        matched_entries: entries.len(),
        matched_targets: entries.len(),
        targets: entries.len(),
    })
}

pub fn import(config_path: &Path) -> Result<ImportSummary> {
    let config_path = fs::canonicalize(config_path)?;
    let (data, config_provenance) = read_input(&config_path, "import_config")?;
    let mut config: ImportConfig = serde_json::from_slice(&data)?;
    let enabled_feature_types: &[&str] = match (config.schema_version, &config.feature_types) {
        (1, None) => &["Signal", "Chain"],
        (2 | 3, None) => &["Signal", "Transit peptide", "Propeptide", "Chain"],
        (3, Some(types)) => feature_names(types)?,
        (1 | 2, Some(_)) => return Err("feature_types requires UniProt schema_version 3".into()),
        _ => return Err("UniProt import requires schema_version 1, 2 or 3".into()),
    };
    let include_chains = config.schema_version == 3;
    let base = config_path.parent().ok_or("Config has no parent")?;
    for path in [
        &mut config.fasta,
        &mut config.uniprot_json,
        &mut config.out_dir,
    ] {
        if path.is_relative() {
            *path = base.join(&*path);
        }
    }
    let (data, fasta_provenance) = read_input(&config.fasta, "fasta")?;
    let proteins = parse_fasta(&data)?;
    let index = by_accession(&proteins);
    let (data, json_provenance) = read_input(&config.uniprot_json, "uniprot_json")?;
    let json: Value = serde_json::from_slice(&data)?;
    let ValidatedEntries {
        entries,
        missing_sequence,
    } = validated_entries(&json)?;
    let mut evidence = Vec::new();
    let mut audit = Vec::new();
    let mut supported = 0;
    let mut ignored = 0;
    for &Entry {
        accession,
        sequence,
        features,
    } in &entries
    {
        let matched = index.get(accession).map(Vec::as_slice).unwrap_or_default();
        for (index, feature) in features.iter().enumerate() {
            let kind = feature["type"]
                .as_str()
                .ok_or("Missing UniProt feature type")?;
            if !enabled_feature_types.contains(&kind) {
                ignored += 1;
                continue;
            }
            supported += 1;
            let begin = exact_position(&feature["location"]["start"]);
            let end = exact_position(&feature["location"]["end"]);
            let boundary = match (begin, end) {
                (Some(begin), Some(end)) if begin > 0 && begin <= end && end <= sequence.len() => {
                    if kind == "Chain" {
                        Ok(begin)
                    } else if config.schema_version == 1 && begin != 1 {
                        Err("signal_not_at_reference_start")
                    } else if config.schema_version == 1 && end == sequence.len() {
                        Err("signal_covers_entire_sequence")
                    } else if end == sequence.len() {
                        Err("no_residue_after_cleavage")
                    } else {
                        Ok(end + 1)
                    }
                }
                (None, _) | (_, None) => Err("non_exact_or_missing_location"),
                _ => Err("feature_location_out_of_range"),
            };
            let parents: Vec<_> = if matched.is_empty() {
                vec![None]
            } else {
                matched.iter().map(|p| Some(*p)).collect()
            };
            for parent in parents {
                let mut template = FeatureAudit {
                    accession: accession.to_owned(),
                    parent_id: parent.map(|p| p.id.clone()).unwrap_or_default(),
                    feature_index: index + 1,
                    feature_type: kind.to_owned(),
                    derived_start: String::new(),
                    status: "rejected".to_owned(),
                    reason: String::new(),
                    feature_json: serde_json::to_string(feature)?,
                    interval: include_chains.then(IntervalAudit::default),
                };
                let checked = match parent {
                    None => Err("accession_not_in_fasta"),
                    Some(p) if p.sequence != sequence => Err("reference_sequence_mismatch"),
                    Some(_)
                        if feature["location"].get("sequence").is_some()
                            || feature.get("molecule").is_some() =>
                    {
                        Err("explicit_feature_sequence_reference_not_supported")
                    }
                    Some(_) => boundary,
                };
                let start = match checked {
                    Err(reason) => {
                        template.reason = reason.to_owned();
                        audit.push(template);
                        continue;
                    }
                    Ok(start) => start,
                };
                let parent = parent.ok_or("Internal parent mapping error")?;
                let length = sequence.len();
                let chain_end = end.filter(|_| include_chains && kind == "Chain");
                let suffix = if chain_end == Some(length) {
                    "suffix_and_exact_chain"
                } else {
                    "suffix"
                };
                let extra = chain_end
                    .filter(|&stop| stop < length)
                    .map(|stop| (stop, "exact_chain"));
                for (stop, role) in std::iter::once((length, suffix)).chain(extra) {
                    let mut row = template.clone();
                    let mut evidence_id = format!(
                        "uniprot:{accession}:{}:feature-{}",
                        json_provenance.sha256,
                        index + 1
                    );
                    if let Some(interval) = &mut row.interval {
                        interval.derived_end = Some(stop);
                        interval.representation = role;
                        evidence_id.push(':');
                        evidence_id.push_str(role);
                        interval.evidence_id = evidence_id.clone();
                    }
                    if start != 1 || include_chains {
                        row.derived_start = start.to_string();
                    }
                    if start == 1 && stop == length {
                        row.reason = "already_reference_start".to_owned();
                    } else if config.schema_version >= 2
                        && start == 2
                        && stop == length
                        && sequence.starts_with('M')
                    {
                        row.reason = "initiator_methionine_removal".to_owned();
                    } else {
                        row.status = "accepted".to_owned();
                        evidence.push(Evidence {
                            parent_id: parent.id.clone(),
                            start: start.to_string(),
                            source: "uniprot".to_owned(),
                            evidence_id,
                            parent_sha256: parent.sha256.clone(),
                            peptide: String::new(),
                            end: include_chains.then(|| stop.to_string()),
                        });
                    }
                    audit.push(row);
                }
            }
        }
    }
    evidence.sort_by(|a, b| {
        (&a.parent_id, &a.start, &a.evidence_id).cmp(&(&b.parent_id, &b.start, &b.evidence_id))
    });
    audit.sort_by(|a, b| {
        (&a.accession, &a.parent_id, a.feature_index).cmp(&(
            &b.accession,
            &b.parent_id,
            b.feature_index,
        ))
    });
    let summary = ImportSummary {
        enabled_feature_types,
        json_entries: entries.len() + missing_sequence.len(),
        skipped_missing_sequence: missing_sequence.len(),
        supported_features: supported,
        ignored_features: ignored,
        accepted_evidence_rows: evidence.len(),
        rejected_feature_mappings: audit.iter().filter(|row| row.status == "rejected").count(),
    };
    let mut evidence_headers = vec![
        "parent_id",
        "start",
        "source",
        "evidence_id",
        "parent_sha256",
        "peptide",
    ];
    let mut audit_headers = vec![
        "accession",
        "parent_id",
        "feature_index",
        "feature_type",
        "derived_start",
        "status",
        "reason",
        "feature_json",
    ];
    if include_chains {
        evidence_headers.push("end");
        audit_headers.extend(["derived_end", "representation", "evidence_id"]);
    }
    let files = vec![
        (
            "normalized.boundaries.tsv",
            tsv(&evidence_headers, &evidence)?,
        ),
        ("import_audit.tsv", tsv(&audit_headers, &audit)?),
    ];
    let limitations: &[&str] = if config.schema_version == 1 {
        &[
            "Only exact Signal and Chain locations are enabled in this initial adapter.",
            "Other feature types, including Propeptide and Transit peptide, are ignored and counted, not guessed.",
            "Signal must begin at reference residue 1; sequence must match the supplied FASTA exactly.",
            "A Chain start becomes a suffix search representation; its annotated C terminus is retained in audit, not used to trim the output.",
            "Annotation support is not proof of sample-specific occurrence or a free reactive N-terminal amine.",
        ]
    } else if include_chains {
        &[
            "Mode B: v2 suffixes plus exact Chain intervals, in one-based inclusive parent coordinates.",
            "Both endpoints must be EXACT and in range on the accession-matched FASTA sequence; explicit sequence references are rejected.",
            "Signal, Transit peptide and Propeptide yield only the downstream suffix when a following residue exists.",
            "No concatenation or inferred prefixes. Full reference and initiator-M-only loss are not added; shorter Chains can start at 1 or 2.",
            "Audit counts are per proposed mapping. An exact Chain ending at the parent C terminus and its suffix share one row.",
        ]
    } else {
        &[
            "Both endpoints must be EXACT and in range on the accession-matched FASTA sequence; explicit sequence references are rejected.",
            "Signal, Transit peptide and Propeptide yield end + 1 even for internal segments; a following residue is required.",
            "Each Chain start > 1 is independent. Suffixes extend to the original C terminus, without joining or trimming chains.",
            "All feature types exclude start 2 when the parent begins with M. Other mappings and same-start evidence are retained.",
            "Annotation support is not proof of sample-specific occurrence or a free reactive N-terminal amine.",
        ]
    };
    let mut manifest = serde_json::json!({
        "schema_version": config.schema_version, "operation": "import-uniprot", "software_version": env!("CARGO_PKG_VERSION"),
        "config": config, "inputs": [config_provenance, fasta_provenance, json_provenance], "summary": summary,
        "skipped_missing_sequence_accessions": missing_sequence,
        "enabled_feature_types": enabled_feature_types,
        "limitations": limitations
    });
    if include_chains {
        manifest["output_contract"] = serde_json::json!("normalized-interval-evidence-v2");
    }
    write_bundle(&config.out_dir, files, manifest)?;
    Ok(summary)
}
