//! Explicit cleavage triples: name, then one or more (residues, exclusions, C/N).
use crate::Result;

#[derive(Debug)]
struct Cleavage {
    residues: Vec<u8>,
    exclusions: Vec<u8>,
    side: u8,
}
#[derive(Debug)]
pub struct EnzymeRule(Vec<Cleavage>);
impl EnzymeRule {
    pub fn parse(text: &str) -> Result<Self> {
        let fields: Vec<_> = text.split_whitespace().collect();
        if fields.len() < 4 || !(fields.len() - 1).is_multiple_of(3) || fields[0] == "NoEnzyme" {
            return Err("Provide a full protease rule such as 'Trypsin KR _ C'; bare names and NoEnzyme are unsupported for N-terminal classification".into());
        }
        let mut rules = Vec::new();
        for triple in fields[1..].chunks(3) {
            let valid = |s: &str| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b"ACDEFGHIKLMNPQRSTVWYBXZJUO".contains(&b))
            };
            if !valid(triple[0])
                || (triple[1] != "_" && !valid(triple[1]))
                || !["C", "N"].contains(&triple[2])
            {
                return Err(format!("Invalid enzyme cleavage triple: {}", triple.join(" ")).into());
            }
            rules.push(Cleavage {
                residues: triple[0].as_bytes().to_vec(),
                exclusions: if triple[1] == "_" {
                    Vec::new()
                } else {
                    triple[1].as_bytes().to_vec()
                },
                side: triple[2].as_bytes()[0],
            });
        }
        Ok(Self(rules))
    }
    /// `boundary` is the number of residues to its left (0-based cut coordinate).
    pub fn permits_cut(&self, sequence: &[u8], boundary: usize) -> bool {
        if boundary > sequence.len() {
            return false;
        }
        if boundary == 0 || boundary == sequence.len() {
            return true;
        }
        let left = sequence[boundary - 1];
        let right = sequence[boundary];
        self.0.iter().any(|r| match r.side {
            b'C' => r.residues.contains(&left) && !r.exclusions.contains(&right),
            b'N' => r.residues.contains(&right) && !r.exclusions.contains(&left),
            _ => false,
        })
    }
    pub fn n_terminal_specific(
        &self,
        sequence: &[u8],
        offset: usize,
        allow_initial_met: bool,
    ) -> bool {
        self.permits_cut(sequence, offset)
            || (allow_initial_met && offset == 1 && sequence.first() == Some(&b'M'))
    }
}
