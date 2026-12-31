use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(crate) fn explicit_value<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub schema_version: u32,
    pub fasta: PathBuf,
    pub evidence_tsv: EvidenceFiles,
    pub out_dir: PathBuf,
    #[serde(default)]
    pub reduction: Reduction,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum EvidenceFiles {
    One(PathBuf),
    Many(Vec<PathBuf>),
}
impl EvidenceFiles {
    pub fn paths(&self) -> &[PathBuf] {
        match self {
            Self::One(path) => std::slice::from_ref(path),
            Self::Many(paths) => paths,
        }
    }
    fn paths_mut(&mut self) -> &mut [PathBuf] {
        match self {
            Self::One(path) => std::slice::from_mut(path),
            Self::Many(paths) => paths,
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reduction {
    #[serde(default)]
    pub enabled: bool,
    pub keep_ids: Option<PathBuf>,
}

impl Config {
    pub fn resolve_paths(&mut self, base: &Path) {
        fn resolve(base: &Path, path: &mut PathBuf) {
            if path.is_relative() {
                *path = base.join(&*path);
            }
        }
        resolve(base, &mut self.fasta);
        for path in self.evidence_tsv.paths_mut() {
            resolve(base, path);
        }
        resolve(base, &mut self.out_dir);
        if let Some(path) = &mut self.reduction.keep_ids {
            resolve(base, path);
        }
    }
}

#[derive(Debug, Clone)]
pub struct Protein {
    pub id: String,
    pub header: String,
    pub sequence: String,
    pub sha256: String,
}

/// Normalized, upstream-selected boundary evidence, NOT a native search report.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub parent_id: String,
    pub start: String,
    pub source: String,
    pub evidence_id: String,
    pub parent_sha256: String,
    #[serde(default)]
    pub peptide: String,
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub end: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mapping {
    pub entry_id: String,
    pub parent_id: String,
    pub start: usize,
    pub end: usize,
    pub kind: String,
    pub sequence_sha256: String,
}

impl Mapping {
    pub fn original_position(&self, entry_position: usize) -> Option<usize> {
        if self.start == 0 || self.end < self.start || entry_position == 0 {
            return None;
        }
        let position = self.start.checked_add(entry_position - 1)?;
        (position <= self.end).then_some(position)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct EvidenceAudit {
    pub input_record: usize,
    pub parent_id: String,
    pub start: String,
    pub source: String,
    pub evidence_id: String,
    pub parent_sha256: String,
    pub peptide: String,
    pub entry_id: String,
    pub status: String,
    pub reason: String,
    pub input_evidence_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ParentDecision {
    pub parent_id: String,
    pub retained: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Summary {
    pub input_proteins: usize,
    pub retained_proteins: usize,
    pub input_evidence_rows: usize,
    pub accepted_evidence_rows: usize,
    pub rejected_evidence_rows: usize,
    pub unique_boundaries: usize,
    pub added_fasta_entries: usize,
    pub reused_boundary_sequences: usize,
    pub target_entries: usize,
    pub input_residues: usize,
    pub output_residues: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct InputProvenance {
    pub role: String,
    pub path: PathBuf,
    pub sha256: String,
    pub bytes: usize,
}

#[derive(Debug, Serialize)]
pub struct OutputProvenance {
    pub name: String,
    pub sha256: String,
    pub bytes: usize,
}

#[derive(Debug)]
pub struct PreparedBuild {
    pub config: Config,
    pub entries: Vec<Protein>,
    pub mappings: Vec<Mapping>,
    pub evidence: Vec<EvidenceAudit>,
    pub parents: Vec<ParentDecision>,
    pub summary: Summary,
    pub inputs: Vec<InputProvenance>,
}
