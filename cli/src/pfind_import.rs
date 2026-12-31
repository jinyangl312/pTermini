//! Import the native pFind.spectra field contract without running pFind or rescoring.
use crate::Result;
use crate::enzyme::EnzymeRule;
use crate::input::{parse_fasta, read_input, valid_sequence};
use crate::model::{Evidence, explicit_value};
use crate::output::{tsv, write_bundle};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

mod terminal;
use terminal::{Endpoint, EndpointSupport, TerminalAudit};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub(crate) enum BoundaryPolicy {
    #[serde(rename = "2scan_or_near60")]
    TwoScansOrNear60,
    #[serde(rename = "2scan_or_near50")]
    TwoScansOrNear50,
    #[serde(rename = "scans")]
    Scans,
    #[serde(rename = "near60")]
    Near60,
    #[serde(rename = "full")]
    Full,
    #[serde(rename = "mono-loop")]
    MonoLoop,
    #[serde(rename = "scans,mono-loop")]
    ScansMonoLoop,
    #[serde(rename = "near60,mono-loop")]
    Near60MonoLoop,
    #[serde(rename = "scans,near60,mono-loop")]
    ScansNear60MonoLoop,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ImportConfig {
    schema_version: u32,
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    boundary_policy: Option<BoundaryPolicy>,
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    parent_scan_rescue: Option<bool>,
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    xlink_ini: Option<PathBuf>,
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    linker: Option<String>,
    fasta: PathBuf,
    expected_fasta_sha256: String,
    spectra: PathBuf,
    out_dir: PathBuf,
    enzyme_rule: String,
    max_engine_q_value: f64,
    il_equivalent: bool,
    allow_initial_methionine_removal: bool,
    require_enzymatic_c_terminus: bool,
    max_mappings_per_sequence: usize,
    discovery_group: String,
}

#[derive(Clone, Debug, Serialize)]
struct Audit {
    input_record: usize,
    file_name: String,
    observed_sequence: String,
    raw_modification: String,
    raw_proteins: String,
    raw_positions: String,
    raw_specificity: String,
    raw_q_value: String,
    raw_final_score: String,
    raw_target_decoy: String,
    remapped_parent_id: String,
    remapped_start: String,
    reference_peptide: String,
    n_enzymatic: Option<bool>,
    c_enzymatic: Option<bool>,
    mapping_count: usize,
    mapping_count_is_lower_bound: bool,
    status: String,
    reason: String,
    raw_row_json: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    support: Option<SupportAudit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    terminal: Option<TerminalAudit>,
}

#[derive(Clone, Debug, Serialize)]
struct SupportAudit {
    boundary_policy: BoundaryPolicy,
    scan_raw: String,
    scan_number: Option<u64>,
    scan_status: &'static str,
    distinct_scans: Option<usize>,
    boundary_decision: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    other_parent_scans: Option<String>,
}

fn dta_title(title: &str) -> Option<(&str, u64, u64)> {
    let mut parts = title.trim().rsplitn(6, '.');
    if !parts.next()?.eq_ignore_ascii_case("dta") {
        return None;
    }
    parts.next()?.parse::<u64>().ok()?;
    let charge = parts.next()?.parse::<u64>().ok()?;
    let end_scan = parts.next()?.parse::<u64>().ok()?;
    let scan = parts.next()?.parse::<u64>().ok()?;
    let raw = parts.next()?.trim();
    if raw.is_empty() || scan != end_scan || scan == 0 || charge == 0 {
        return None;
    }
    Some((raw, scan, charge))
}

impl SupportAudit {
    fn new(policy: BoundaryPolicy, fields: &BTreeMap<&str, &str>, audit_parent: bool) -> Self {
        let conflicts = |column: &str, expected: u64| {
            fields
                .get(column)
                .is_some_and(|value| value.trim().parse::<u64>().ok() != Some(expected))
        };
        let (raw, scan_number, scan_status) = match dta_title(fields["File_Name"]) {
            None => ("", None, "invalid_dta_title"),
            Some((_, scan, _)) if conflicts("Scan_No", scan) => ("", None, "scan_no_mismatch"),
            Some((_, _, charge)) if conflicts("Charge", charge) => ("", None, "charge_mismatch"),
            Some((raw, scan, _)) => (raw, Some(scan), "parsed"),
        };
        Self {
            boundary_policy: policy,
            scan_raw: raw.to_owned(),
            scan_number,
            scan_status,
            distinct_scans: None,
            boundary_decision: "not_eligible",
            other_parent_scans: audit_parent.then(String::new),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ImportSummary {
    pub input_rows: usize,
    pub accepted_input_rows: usize,
    pub rejected_input_rows: usize,
    pub accepted_boundary_evidence_rows: usize,
    pub audit_rows: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal_evidence: Option<TerminalCounts>,
}

#[derive(Debug, Serialize)]
pub struct TerminalCounts {
    pub accepted_mapping_rows: usize,
    pub direct_n: usize,
    pub direct_c: usize,
    pub inferred_downstream_n: usize,
}

fn folded(sequence: &str, il_equivalent: bool) -> String {
    if il_equivalent {
        sequence.replace('I', "L")
    } else {
        sequence.to_owned()
    }
}

// Inputs are validated ASCII amino-acid strings. Advance one residue after a hit
// so overlapping occurrences are preserved, unlike str::match_indices.
fn overlapping_offsets<'a>(parent: &'a str, peptide: &'a str) -> impl Iterator<Item = usize> + 'a {
    debug_assert!(parent.is_ascii() && peptide.is_ascii());
    let mut from = 0;
    std::iter::from_fn(move || {
        if peptide.is_empty() || from > parent.len() {
            return None;
        }
        let offset = parent[from..].find(peptide)? + from;
        from = offset + 1;
        Some(offset)
    })
}

pub fn import(config_path: &Path) -> Result<ImportSummary> {
    import_report(config_path, false)
}

pub(crate) fn import_report(config_path: &Path, require_data: bool) -> Result<ImportSummary> {
    let config_path = fs::canonicalize(config_path)?;
    let (data, config_provenance) = read_input(&config_path, "pfind_import_config")?;
    let mut config: ImportConfig = serde_json::from_slice(&data)?;
    let bilateral = config.schema_version == 4;
    let use_marker = config
        .boundary_policy
        .is_some_and(BoundaryPolicy::uses_marker);
    if !bilateral && (use_marker || config.xlink_ini.is_some() || config.linker.is_some()) {
        return Err("Linker marker filtering requires pFind import schema_version 4".into());
    }
    if config.xlink_ini.is_some() != use_marker || config.linker.is_some() != use_marker {
        return Err("Set both xlink_ini and linker exactly when using mono-loop".into());
    }
    if config.schema_version < 3 && config.parent_scan_rescue.is_some() {
        return Err("parent_scan_rescue requires pFind import schema_version 3".into());
    }
    match config.schema_version {
        1 if config.boundary_policy.is_some() => {
            return Err("boundary_policy requires pFind import schema_version 2, 3 or 4".into());
        }
        1 => {}
        2 => {
            if matches!(
                config.boundary_policy,
                Some(
                    BoundaryPolicy::TwoScansOrNear60
                        | BoundaryPolicy::Scans
                        | BoundaryPolicy::Near60
                )
            ) {
                return Err(
                    "2scan_or_near60, scans and near60 require pFind import schema_version 3"
                        .into(),
                );
            }
            config
                .boundary_policy
                .get_or_insert(BoundaryPolicy::TwoScansOrNear50);
        }
        3 | 4 => {
            if bilateral && !config.require_enzymatic_c_terminus {
                return Err("v4 requires an enzymatic C terminus for direct N evidence".into());
            }
            if bilateral
                && matches!(
                    config.boundary_policy,
                    Some(BoundaryPolicy::TwoScansOrNear50)
                )
            {
                return Err("2scan_or_near50 is only available in pFind v2 and v3".into());
            }
            config
                .boundary_policy
                .get_or_insert(BoundaryPolicy::TwoScansOrNear60);
            if config.parent_scan_rescue == Some(true) {
                return Err(
                    "parent_scan_rescue=true is no longer supported; omit the field or set it to false"
                        .into(),
                );
            }
            config.parent_scan_rescue.get_or_insert(false);
        }
        _ => return Err("pFind import requires schema_version 1, 2, 3 or 4".into()),
    }
    if !config.max_engine_q_value.is_finite() || !(0.0..=1.0).contains(&config.max_engine_q_value) {
        return Err("max_engine_q_value must be finite and within [0,1]".into());
    }
    if config.discovery_group.trim().is_empty() || config.max_mappings_per_sequence == 0 {
        return Err("discovery_group and a positive max_mappings_per_sequence are required".into());
    }
    let enzyme = EnzymeRule::parse(&config.enzyme_rule)?;
    let base = config_path.parent().ok_or("Config has no parent")?;
    let mut marker_input = None;
    let markers = if let (Some(path), Some(linker)) = (&mut config.xlink_ini, &config.linker) {
        if path.is_relative() {
            *path = base.join(&*path);
        }
        let names = crate::pfind_search::marker_names(path, linker)?;
        marker_input = Some(read_input(path, "xlink_ini")?.1);
        Some(names)
    } else {
        None
    };
    for path in [&mut config.fasta, &mut config.spectra, &mut config.out_dir] {
        if path.is_relative() {
            *path = base.join(&*path);
        }
    }
    let (data, fasta_provenance) = read_input(&config.fasta, "discovery_target_fasta")?;
    if !config
        .expected_fasta_sha256
        .eq_ignore_ascii_case(&fasta_provenance.sha256)
    {
        return Err(
            "Discovery FASTA file SHA256 does not match the explicitly configured hash".into(),
        );
    }
    let proteins = parse_fasta(&data)?;
    let normalized_proteins: BTreeMap<_, _> = proteins
        .iter()
        .map(|(id, p)| (id.clone(), folded(&p.sequence, config.il_equivalent)))
        .collect();
    let (data, spectra_provenance) = read_input(&config.spectra, "native_pfind_spectra")?;
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(b'\t')
        .from_reader(data.as_slice());
    let headers = reader.headers()?.clone();
    let mut columns = BTreeMap::new();
    for (index, name) in headers.iter().enumerate() {
        if columns.insert(name.to_owned(), index).is_some() {
            return Err(format!("Duplicate pFind column: {name}").into());
        }
    }
    for name in [
        "File_Name",
        "Sequence",
        "Modification",
        "Proteins",
        "Target/Decoy",
        "Q-value",
        "Final_Score",
    ] {
        if !columns.contains_key(name) {
            return Err(format!("Missing native pFind column: {name}").into());
        }
    }
    let mut candidates = Vec::new();
    let mut scan_support = BTreeMap::<_, EndpointSupport>::new();
    let mut audit = Vec::new();
    let mut mapping_cache: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
    let mut input_rows = 0;
    for (index, record) in reader.records().enumerate() {
        let record = record?;
        if require_data && record.iter().all(|field| field.trim().is_empty()) {
            continue;
        }
        input_rows += 1;
        let field = |name: &str| columns.get(name).and_then(|i| record.get(*i)).unwrap_or("");
        let raw_fields: BTreeMap<_, _> = headers.iter().zip(record.iter()).collect();
        let mut template = Audit {
            input_record: index + 2,
            file_name: field("File_Name").to_owned(),
            observed_sequence: field("Sequence").to_owned(),
            raw_modification: field("Modification").to_owned(),
            raw_proteins: field("Proteins").to_owned(),
            raw_positions: field("Positions").to_owned(),
            raw_specificity: field("Specificity").to_owned(),
            raw_q_value: field("Q-value").to_owned(),
            raw_final_score: field("Final_Score").to_owned(),
            raw_target_decoy: field("Target/Decoy").to_owned(),
            remapped_parent_id: String::new(),
            remapped_start: String::new(),
            reference_peptide: String::new(),
            n_enzymatic: None,
            c_enzymatic: None,
            mapping_count: 0,
            mapping_count_is_lower_bound: false,
            status: "rejected".to_owned(),
            reason: String::new(),
            raw_row_json: serde_json::to_string(&raw_fields)?,
            support: config
                .boundary_policy
                .map(|policy| SupportAudit::new(policy, &raw_fields, config.schema_version == 3)),
            terminal: bilateral.then(|| TerminalAudit {
                psm_marker: markers
                    .as_ref()
                    .map(|names| crate::pfind_search::has_marker(field("Modification"), names)),
                ..TerminalAudit::default()
            }),
        };
        let row_check = || -> std::result::Result<(), &'static str> {
            if template.file_name.is_empty() {
                return Err("missing_file_name");
            }
            if !valid_sequence(&template.observed_sequence) {
                return Err("missing_or_invalid_sequence");
            }
            match template.raw_target_decoy.as_str() {
                "target" => {}
                "decoy" => return Err("engine_decoy"),
                _ => return Err("unknown_target_decoy_label"),
            }
            let q = template
                .raw_q_value
                .parse::<f64>()
                .map_err(|_| "invalid_engine_q_value")?;
            if !q.is_finite() || !(0.0..=1.0).contains(&q) {
                return Err("invalid_engine_q_value");
            }
            if q > config.max_engine_q_value {
                return Err("above_engine_q_value_threshold");
            }
            let score = template
                .raw_final_score
                .parse::<f64>()
                .map_err(|_| "invalid_final_score")?;
            if !score.is_finite() {
                return Err("invalid_final_score");
            }
            Ok(())
        };
        if let Err(reason) = row_check() {
            template.reason = reason.to_owned();
            audit.push(template);
            continue;
        }
        let sequence = folded(&template.observed_sequence, config.il_equivalent);
        let hits = mapping_cache.entry(sequence.clone()).or_insert_with(|| {
            let mut hits = Vec::new();
            for (id, parent) in &normalized_proteins {
                for offset in overlapping_offsets(parent, &sequence) {
                    hits.push((id.clone(), offset));
                    if hits.len() > config.max_mappings_per_sequence {
                        return hits;
                    }
                }
            }
            hits
        });
        template.mapping_count = hits.len();
        if hits.is_empty() {
            template.reason = "sequence_not_in_discovery_fasta".to_owned();
            audit.push(template);
            continue;
        }
        if hits.len() > config.max_mappings_per_sequence {
            template.reason = "mapping_limit_exceeded_no_partial_acceptance".to_owned();
            template.mapping_count_is_lower_bound = true;
            audit.push(template);
            continue;
        }
        for (parent_id, offset) in hits.iter() {
            let parent = &proteins[parent_id];
            let end = *offset + sequence.len();
            let n_specific = enzyme.n_terminal_specific(
                parent.sequence.as_bytes(),
                *offset,
                config.allow_initial_methionine_removal,
            );
            let c_specific = enzyme.permits_cut(parent.sequence.as_bytes(), end);
            let mut row = template.clone();
            row.remapped_parent_id = parent_id.clone();
            row.remapped_start = (offset + 1).to_string();
            row.reference_peptide = parent.sequence[*offset..end].to_owned();
            row.n_enzymatic = Some(n_specific);
            row.c_enzymatic = Some(c_specific);
            if let Some(terminal) = &mut row.terminal {
                terminal.remapped_end = Some(end);
            }
            if n_specific && (!bilateral || c_specific) {
                row.reason = "n_terminus_already_specific".to_owned();
            } else if !n_specific && config.require_enzymatic_c_terminus && !c_specific {
                row.reason = "c_terminus_not_specific".to_owned();
            } else {
                let endpoint = if n_specific {
                    Endpoint::C(end)
                } else {
                    Endpoint::N(offset + 1)
                };
                candidates.push((audit.len(), parent, endpoint));
                if let Some(support) = &row.support {
                    let group = scan_support
                        .entry((parent.id.as_str(), endpoint))
                        .or_default();
                    if let Some(terminal) = &mut row.terminal {
                        terminal.set_endpoint(endpoint);
                        group.marked |= terminal.psm_marker == Some(true);
                    }
                    if let Some(number) = support.scan_number {
                        group.scans.insert((support.scan_raw.clone(), number));
                    }
                }
            }
            audit.push(row);
        }
    }
    if require_data && input_rows == 0 {
        return Err("The pFind report contains no data rows".into());
    }
    let eligible_mappings = candidates.len();
    let mut parent_scans: BTreeMap<&str, BTreeSet<&(String, u64)>> = BTreeMap::new();
    if config.schema_version == 3 {
        for (&(parent_id, _), group) in &scan_support {
            parent_scans
                .entry(parent_id)
                .or_default()
                .extend(&group.scans);
        }
    }
    let mut evidence = Vec::new();
    let mut accepted_rows = BTreeSet::new();
    let mut accepted_mappings = 0;
    let mut direct_c = 0;
    for (audit_index, parent, endpoint) in candidates {
        let row = &mut audit[audit_index];
        if let Some(support) = &mut row.support {
            let group = &scan_support[&(parent.id.as_str(), endpoint)];
            let count = group.scans.len();
            if let Some(terminal) = &mut row.terminal {
                terminal.endpoint_marker = use_marker.then_some(group.marked);
            }
            support.distinct_scans = Some(count);
            if config.schema_version == 3 {
                let others = parent_scans[parent.id.as_str()].len() - count;
                support.other_parent_scans = Some(others.to_string());
            }
            if let Some(reason) = support.boundary_policy.admit(endpoint, group) {
                support.boundary_decision = reason;
            } else {
                support.boundary_decision = "filtered";
                row.reason = support.boundary_policy.rejection(endpoint).to_owned();
                continue;
            }
        }
        row.status = "accepted_boundary".to_owned();
        accepted_rows.insert(row.input_record);
        accepted_mappings += 1;
        let evidence_id = format!(
            "pfind:{}:record-{}",
            spectra_provenance.sha256, row.input_record
        );
        let length = parent.sequence.len();
        let mut emit = |source: &str, start: usize, end: usize| {
            evidence.push(Evidence {
                parent_id: parent.id.clone(),
                start: start.to_string(),
                source: source.to_owned(),
                evidence_id: evidence_id.clone(),
                parent_sha256: parent.sha256.clone(),
                peptide: row.reference_peptide.clone(),
                end: bilateral.then(|| end.to_string()),
            });
        };
        match endpoint {
            Endpoint::N(start) => emit("open_pfind", start, length),
            Endpoint::C(end) => {
                direct_c += 1;
                emit("open_pfind_c", 1, end);
                emit("open_pfind_downstream", end + 1, length);
            }
        }
        if let Some(terminal) = &mut row.terminal {
            terminal.evidence_id = evidence_id;
            terminal.observed_source = match endpoint {
                Endpoint::N(_) => "open_pfind",
                Endpoint::C(_) => {
                    terminal.inferred_source = "open_pfind_downstream";
                    "open_pfind_c"
                }
            };
        }
    }
    evidence.sort_by(|a, b| {
        (&a.parent_id, &a.start, &a.evidence_id).cmp(&(&b.parent_id, &b.start, &b.evidence_id))
    });
    let summary = ImportSummary {
        input_rows,
        accepted_input_rows: accepted_rows.len(),
        rejected_input_rows: input_rows - accepted_rows.len(),
        accepted_boundary_evidence_rows: evidence.len(),
        audit_rows: audit.len(),
        terminal_evidence: bilateral.then_some(TerminalCounts {
            accepted_mapping_rows: accepted_mappings,
            direct_n: accepted_mappings - direct_c,
            direct_c,
            inferred_downstream_n: direct_c,
        }),
    };
    let mut audit_headers = vec![
        "input_record",
        "file_name",
        "observed_sequence",
        "raw_modification",
        "raw_proteins",
        "raw_positions",
        "raw_specificity",
        "raw_q_value",
        "raw_final_score",
        "raw_target_decoy",
        "remapped_parent_id",
        "remapped_start",
        "reference_peptide",
        "n_enzymatic",
        "c_enzymatic",
        "mapping_count",
        "mapping_count_is_lower_bound",
        "status",
        "reason",
        "raw_row_json",
    ];
    if config.boundary_policy.is_some() {
        audit_headers.extend([
            "boundary_policy",
            "scan_raw",
            "scan_number",
            "scan_status",
            "distinct_scans",
            "boundary_decision",
        ]);
    }
    if config.schema_version == 3 {
        audit_headers.push("other_parent_scans");
    }
    let mut evidence_headers = vec![
        "parent_id",
        "start",
        "source",
        "evidence_id",
        "parent_sha256",
        "peptide",
    ];
    if bilateral {
        evidence_headers.push("end");
        audit_headers.extend(TerminalAudit::HEADERS);
    }
    let files = vec![
        (
            "normalized.boundaries.tsv",
            tsv(&evidence_headers, &evidence)?,
        ),
        ("import_audit.tsv", tsv(&audit_headers, &audit)?),
    ];
    let mut inputs = vec![config_provenance, fasta_provenance, spectra_provenance];
    inputs.extend(marker_input);
    let mut manifest = serde_json::json!({
        "schema_version":config.schema_version,"operation":"import-pfind","software_version":env!("CARGO_PKG_VERSION"),
        "config":config,"inputs":inputs,"summary":summary,
        "qvalue_origin":"Input Q-value field, expected native pFind engine report, unchanged and not recalculated",
        "coordinate_origin":"All sequence matches in supplied target FASTA, converted from computed zero-based offsets to one-based starts",
        "limitations":[
            "The reference code and synthetic fixtures establish the field contract; no native engine run has validated this adapter yet.",
            "The discovery FASTA hash is user-specified provenance, not proof of which database the original engine used.",
            "Raw Proteins, Positions, Specificity, Modification and scores are retained but not reinterpreted as unique mappings or chemical proof.",
            "IL equivalence and initial methionine removal are explicit policies; no U/B removal is silently inherited.",
            "A target row with multiple mappings supports ambiguous candidate boundaries, not uniquely localized biological processing.",
            "The engine q-value threshold does not establish boundary-level FDR, independent validation, or sample-specific free N-terminal amines.",
            "Keep this import manifest and audit alongside normalized.boundaries.tsv to preserve upstream evidence."
        ]
    });
    if bilateral {
        manifest["output_contract"] = serde_json::json!("normalized-interval-evidence-v2");
        manifest["coordinate_origin"] = serde_json::json!(
            "One-based inclusive reference coordinates. Direct N: [s,L]. Direct C: [1,e] with inferred downstream [e+1,L]. Both C-derived rows use the upstream reference peptide."
        );
        manifest["scan_support"] = serde_json::json!({
            "boundary_policy": config.boundary_policy, "parent_scan_rescue": false,
            "group_by": ["remapped_parent_id", "direction", "endpoint"],
            "distinct_by": ["scan_raw", "scan_number"],
            "eligible_parent_endpoints": scan_support.len(),
            "eligible_mapping_rows": eligible_mappings,
            "filtered_mapping_rows": eligible_mappings - accepted_mappings,
            "marker_names": markers,
            "rule": "Strictly semi-enzymatic. OR across selected rules: >=2 distinct scans, direct N start <=60, or an eligible PSM with a selected mono/loop marker at the same parent endpoint. Full keeps all eligible mappings.",
            "unresolved_scans": "Invalid or conflicting scans add no support count. All eligible evidence at passing endpoints is retained."
        });
    } else if let Some(policy) = config.boundary_policy {
        manifest["scan_support"] = serde_json::json!({
            "boundary_policy": policy,
            "group_by": ["remapped_parent_id", "remapped_start"],
            "distinct_by": ["scan_raw", "scan_number"],
            "eligible_parent_starts": scan_support.len(),
            "eligible_mapping_rows": eligible_mappings,
            "filtered_mapping_rows": eligible_mappings - evidence.len(),
            "rule": "2scan_or_near50: distinct scans >= 2 OR one-based start <= 50; full: all eligible mappings.",
            "unresolved_scans": "Invalid DTA titles or conflicting Scan_No/Charge contribute no scan; retain all eligible evidence at passing starts."
        });
        if let Some(rescue) = config.parent_scan_rescue {
            let support = &mut manifest["scan_support"];
            support["rule"] = serde_json::json!(
                "2scan_or_near60 / 2scan_or_near50: distinct scans >= 2 OR one-based start <= 60 / 50 respectively; scans: distinct scans >= 2; near60: one-based start <= 60; full: all eligible mappings."
            );
            support["parent_scan_rescue"] = serde_json::json!(rescue);
        }
    }
    write_bundle(&config.out_dir, files, manifest)?;
    Ok(summary)
}
