use super::BoundaryPolicy;
use crate::Result;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Endpoint {
    N(usize),
    C(usize),
}

#[derive(Default)]
pub(super) struct EndpointSupport {
    pub scans: BTreeSet<(String, u64)>,
    pub marked: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub(super) struct TerminalAudit {
    pub remapped_end: Option<usize>,
    pub direction: &'static str,
    pub endpoint: Option<usize>,
    pub psm_marker: Option<bool>,
    pub endpoint_marker: Option<bool>,
    pub observed_source: &'static str,
    pub inferred_source: &'static str,
    pub evidence_id: String,
}

impl TerminalAudit {
    pub const HEADERS: [&str; 8] = [
        "remapped_end",
        "direction",
        "endpoint",
        "psm_marker",
        "endpoint_marker",
        "observed_source",
        "inferred_source",
        "evidence_id",
    ];

    pub fn set_endpoint(&mut self, endpoint: Endpoint) {
        let (direction, position) = match endpoint {
            Endpoint::N(start) => ("N", start),
            Endpoint::C(end) => ("C", end),
        };
        self.direction = direction;
        self.endpoint = Some(position);
    }
}

impl BoundaryPolicy {
    pub(crate) fn from_filter(value: &str) -> Result<Self> {
        match value {
            "default" => return Ok(Self::TwoScansOrNear60),
            "all" => return Ok(Self::Full),
            _ => {}
        }
        let mut scans = false;
        let mut near = false;
        let mut marker = false;
        for item in value.split(',').map(str::trim) {
            match item {
                "scans" if !scans => scans = true,
                "near60" if !near => near = true,
                "mono-loop" if !marker => marker = true,
                _ => return Err("--filter expects default, all, or a nonempty unique subset of scans,near60,mono-loop".into()),
            }
        }
        Ok(match (scans, near, marker) {
            (true, true, true) => Self::ScansNear60MonoLoop,
            (true, false, true) => Self::ScansMonoLoop,
            (false, true, true) => Self::Near60MonoLoop,
            (false, false, true) => Self::MonoLoop,
            (true, true, false) => Self::TwoScansOrNear60,
            (true, false, false) => Self::Scans,
            (false, true, false) => Self::Near60,
            (false, false, false) => return Err("Empty --filter".into()),
        })
    }

    pub(crate) fn uses_marker(self) -> bool {
        matches!(
            self,
            Self::MonoLoop | Self::ScansMonoLoop | Self::Near60MonoLoop | Self::ScansNear60MonoLoop
        )
    }

    pub(super) fn admit(self, endpoint: Endpoint, group: &EndpointSupport) -> Option<&'static str> {
        if matches!(self, Self::Full) {
            return Some("full");
        }
        if !matches!(self, Self::Near60 | Self::MonoLoop | Self::Near60MonoLoop)
            && group.scans.len() >= 2
        {
            return Some("at_least_two_scans");
        }
        if let Endpoint::N(start) = endpoint {
            if matches!(self, Self::TwoScansOrNear50) && start <= 50 {
                return Some("start_le_50");
            }
            if matches!(
                self,
                Self::TwoScansOrNear60
                    | Self::Near60
                    | Self::Near60MonoLoop
                    | Self::ScansNear60MonoLoop
            ) && start <= 60
            {
                return Some("start_le_60");
            }
        }
        (self.uses_marker() && group.marked).then_some("mono_loop")
    }

    pub(super) fn rejection(self, endpoint: Endpoint) -> &'static str {
        match (self, endpoint) {
            (Self::Near60, Endpoint::C(_)) => "near60_direct_n_only",
            (Self::Near60, _) => "start_gt_60",
            (Self::MonoLoop, _) => "no_selected_marker",
            _ if self.uses_marker() => "no_selected_filter_passed",
            _ => "insufficient_scan_support",
        }
    }
}
