use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const TYPES: [&str; 4] = ["Signal", "Transit", "Propeptide", "Chain"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PfindMode {
    Existing,
    Search,
    Skip,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Form {
    pub fasta: String,
    pub types: [bool; 4],
    pfind: PfindMode,
    pub result: String,
    pub bin: String,
    pub spectra: String,
    pub add_mono: bool,
    pub ini: String,
    pub linker: String,
    pub scans: bool,
    pub near: bool,
    pub with_mono: bool,
    pub all: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            fasta: String::new(),
            types: [true; 4],
            pfind: PfindMode::Existing,
            result: String::new(),
            bin: String::new(),
            spectra: String::new(),
            add_mono: false,
            ini: String::new(),
            linker: String::new(),
            scans: true,
            near: true,
            with_mono: false,
            all: false,
        }
    }
}

pub struct Spec {
    pub args: Vec<OsString>,
    pub missing_json: Option<PathBuf>,
}

impl Spec {
    pub fn fetch(mut self) -> Self {
        if self.missing_json.take().is_some() {
            self.args.push("--fetch-uniprot".into());
        }
        self
    }

    pub fn local(mut self, json: PathBuf) -> Result<Self, String> {
        if !json.is_file() || !extension(&json, &["json"]) {
            return Err("Choose an existing UniProt JSON file.".into());
        }
        self.missing_json = None;
        self.args.extend(["--uniprot".into(), json.into()]);
        Ok(self)
    }
}

pub fn result_folder_command(fasta: &Path) -> Result<Command, String> {
    let folder = fasta
        .parent()
        .filter(|_| fasta.is_absolute() && fasta.is_file())
        .ok_or("The output FASTA is no longer available.")?;
    let windows = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("Cannot locate Windows Explorer.")?;
    let mut command = Command::new(windows.join("explorer.exe"));
    command.arg(folder);
    Ok(command)
}

fn clean(value: &str) -> &str {
    let value = value.trim();
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(value)
}

fn path(value: &str, label: &str) -> Result<PathBuf, String> {
    let value = clean(value);
    if value.is_empty() || value.contains(['"', '\0', '\n', '\r']) {
        return Err(format!("Choose a valid {label}."));
    }
    std::path::absolute(value).map_err(|error| format!("Invalid {label}: {error}"))
}

fn extension(file: &Path, allowed: &[&str]) -> bool {
    file.extension()
        .is_some_and(|suffix| allowed.iter().any(|ext| suffix.eq_ignore_ascii_case(ext)))
}

fn file(value: &str, label: &str, allowed: &[&str]) -> Result<PathBuf, String> {
    let file = path(value, label)?;
    if !file.is_file() || (!allowed.is_empty() && !extension(&file, allowed)) {
        return Err(format!("Invalid {label}: {}", file.display()));
    }
    Ok(file)
}

fn linkers(ini: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(ini)
        .map_err(|error| format!("Cannot read {}: {error}", ini.display()))?;
    let invalid = || format!("Invalid linker list in {}.", ini.display());
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with([';', '#']));
    if lines.next() != Some("[xlink]") {
        return Err(invalid());
    }
    let count = lines
        .next()
        .and_then(|line| line.split_once('='))
        .filter(|(key, _)| key.trim() == "total")
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .ok_or_else(invalid)?;
    let mut names = Vec::new();
    for index in 1..=count {
        let (key, label) = lines
            .next()
            .and_then(|line| line.split_once('='))
            .ok_or_else(invalid)?;
        let (name, _) = lines
            .next()
            .and_then(|line| line.split_once('='))
            .ok_or_else(invalid)?;
        let name = name.trim();
        if key.trim() != format!("name{index}")
            || label.split_whitespace().next() != Some(name)
            || names.iter().any(|known| known == name)
        {
            return Err(invalid());
        }
        names.push(name.to_owned());
    }
    if lines.next().is_some() {
        return Err(invalid());
    }
    if names.is_empty() {
        Err(format!("No linker names found in {}.", ini.display()))
    } else {
        Ok(names)
    }
}

impl Form {
    pub fn pfind(&self) -> PfindMode {
        self.pfind
    }

    pub fn set_pfind(&mut self, mode: PfindMode) {
        if self.pfind != mode {
            self.pfind = mode;
            self.ini.clear();
            self.clear_linker();
        }
    }

    fn clear_linker(&mut self) {
        self.linker.clear();
        self.with_mono = false;
        self.add_mono = false;
    }

    pub fn has_linker(&self) -> bool {
        self.pfind != PfindMode::Skip && !self.linker.is_empty()
    }

    pub fn mono_filter(&self) -> bool {
        self.has_linker() && !self.all && self.with_mono
    }

    pub fn needs_linker(&self) -> bool {
        self.mono_filter()
            || (self.pfind == PfindMode::Search && self.has_linker() && self.add_mono)
    }

    pub fn uses_bin_ini(&self) -> bool {
        self.pfind == PfindMode::Search && clean(&self.ini).is_empty()
    }

    fn ini_path(&self) -> Result<PathBuf, String> {
        if self.uses_bin_ini() {
            Ok(path(&self.bin, "pFind bin folder")?.join("xlink.ini"))
        } else {
            path(&self.ini, "linker INI file")
        }
    }

    pub fn load_linkers(&mut self, restore: bool) -> Result<Vec<String>, String> {
        let source = if self.uses_bin_ini() {
            &self.bin
        } else {
            &self.ini
        };
        let names = if self.pfind == PfindMode::Skip || clean(source).is_empty() {
            Ok(Vec::new())
        } else {
            self.ini_path().and_then(|ini| linkers(&ini))
        };
        if !restore || !names.as_ref().is_ok_and(|list| list.contains(&self.linker)) {
            self.clear_linker();
        }
        names
    }

    pub fn select_linker(&mut self, name: &str) -> Result<Vec<String>, String> {
        let first = !self.has_linker();
        name.clone_into(&mut self.linker);
        let names = self.load_linkers(true);
        if first && self.has_linker() {
            self.with_mono = true;
        }
        names
    }

    fn filter(&self) -> Result<&'static str, String> {
        if self.all {
            return Ok("all");
        }
        match (self.scans, self.near, self.mono_filter()) {
            (true, true, false) => Ok("default"),
            (true, false, false) => Ok("scans"),
            (false, true, false) => Ok("near60"),
            (true, true, true) => Ok("scans,near60,mono-loop"),
            (true, false, true) => Ok("scans,mono-loop"),
            (false, true, true) => Ok("near60,mono-loop"),
            (false, false, true) => Ok("mono-loop"),
            (false, false, false) => Err("Select a condition or choose No filter.".into()),
        }
    }

    pub fn validate(&self) -> Result<Spec, String> {
        let fasta = file(&self.fasta, "UniProt FASTA file", &["fasta", "fa", "faa"])?;
        let json = fasta.with_extension("json");
        let missing_json = match fs::metadata(&json) {
            Ok(meta) if meta.is_file() => None,
            Ok(_) => return Err(format!("Expected a JSON file: {}", json.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(json),
            Err(error) => return Err(format!("Cannot check {}: {error}", json.display())),
        };
        let selected = TYPES
            .into_iter()
            .zip(self.types)
            .filter(|(_, enabled)| *enabled)
            .map(|(name, _)| name.to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(",");
        if selected.is_empty() {
            return Err("Select at least one peptide type.".into());
        }
        let mut args: Vec<OsString> = vec![
            "run".into(),
            "--fasta".into(),
            fasta.into(),
            "--types".into(),
            selected.into(),
        ];
        if self.pfind != PfindMode::Skip {
            let filter = self.filter()?;
            if self.pfind == PfindMode::Search {
                let bin = path(&self.bin, "pFind bin folder")?;
                if !bin.is_dir() {
                    return Err("Choose an existing pFind bin folder.".into());
                }
                args.extend(["--pfind-bin".into(), bin.into()]);
                if self.spectra.trim().is_empty() {
                    return Err("Add at least one PF2 or RAW file.".into());
                }
                for line in self.spectra.lines().filter(|line| !line.trim().is_empty()) {
                    let input = file(line, "PF2 or RAW file", &["pf2", "raw"])?;
                    args.extend(["--spectra".into(), input.into()]);
                }
            } else {
                let result = path(&self.result, "pFind result folder or .spectra file")?;
                if !(result.is_dir() || result.is_file() && extension(&result, &["spectra"])) {
                    return Err("Choose a pFind result folder or .spectra file.".into());
                }
                args.extend(["--pfind-result".into(), result.into()]);
            }
            if self.needs_linker() {
                let ini = self.ini_path()?;
                if !linkers(&ini)?.contains(&self.linker) {
                    return Err("Select a linker from the current INI file.".into());
                }
                args.extend([
                    "--xlink-ini".into(),
                    ini.into(),
                    "--linker".into(),
                    self.linker.clone().into(),
                ]);
            }
            args.extend(["--filter".into(), filter.into()]);
        }
        Ok(Spec { args, missing_json })
    }
}
