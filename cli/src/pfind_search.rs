mod config;
mod linker;

use crate::Result;
use config::Template;
use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const REPORT: &str = "pFind-Filtered.spectra";
const DEFAULT_FIND: &[u8] = include_bytes!("../pFind.cfg");
const ENZYME: &str = "Trypsin KR _ C";
const SEARCH_TOOLS: &[&str] = &[
    "ACGen.exe",
    "Searcher.exe",
    "SearchEngine.exe",
    "TagSearcher.exe",
    "PSSearcher.exe",
    "ReRanker.exe",
    "Group.exe",
    "Summary.exe",
];

pub fn marker_names(path: &Path, linker: &str) -> Result<BTreeSet<String>> {
    Ok(linker::load_modifications(path, linker)?
        .into_iter()
        .map(|(name, _)| name)
        .collect())
}

pub fn has_marker(modification: &str, names: &BTreeSet<String>) -> bool {
    modification
        .split(';')
        .filter_map(|entry| entry.split_once(','))
        .any(|(position, name)| {
            let position = position.trim();
            !position.starts_with('+')
                && position.parse::<usize>().is_ok()
                && names.contains(name.trim())
        })
}

pub fn search(
    bin: &Path,
    fasta: &Path,
    spectra: &[PathBuf],
    output: &Path,
    xlink: Option<(&Path, &str)>,
) -> Result<PathBuf> {
    let cli = env::current_exe()?;
    search_with(bin, fasta, spectra, output, xlink, &cli, run)
}

fn run(bin: &Path, runtime: &Path, executable: &str, cfg: &Path) -> Result<()> {
    let log_path = runtime.join(format!("{executable}.log"));
    let log = File::create_new(&log_path)?;
    let path = env::var_os("PATH").unwrap_or_default();
    let path = env::join_paths(std::iter::once(bin.to_owned()).chain(env::split_paths(&path)))?;
    let status = Command::new(bin.join(executable))
        .arg(cfg)
        .current_dir(runtime)
        .env("PATH", path)
        .env("TEMP", runtime)
        .env("TMP", runtime)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()
        .map_err(|err| format!("Cannot start {}: {err}", bin.join(executable).display()))?;
    if !status.success() {
        return Err(format!("{executable} failed ({status}); see {}", log_path.display()).into());
    }
    Ok(())
}

fn nonempty(path: &Path) -> Result<()> {
    let metadata = fs::metadata(path).map_err(|err| format!("{}: {err}", path.display()))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(format!("Expected a nonempty file: {}", path.display()).into());
    }
    Ok(())
}

fn copy(source: &Path, target: &Path) -> Result<()> {
    fs::copy(source, target).map_err(|err| {
        format!(
            "Cannot copy {} to {}: {err}",
            source.display(),
            target.display()
        )
    })?;
    nonempty(target)
}

fn engine_path(path: &Path) -> Result<&str> {
    let value = path.to_str().ok_or("Invalid pFind path encoding")?;
    if !value.is_ascii() || value.contains(['\r', '\n', '"', '%', '\0']) {
        return Err(format!("Use a plain ASCII path for native pFind: {value:?}").into());
    }
    Ok(value)
}

fn search_with(
    bin: &Path,
    fasta: &Path,
    spectra: &[PathBuf],
    output: &Path,
    xlink: Option<(&Path, &str)>,
    cli: &Path,
    mut execute: impl FnMut(&Path, &Path, &str, &Path) -> Result<()>,
) -> Result<PathBuf> {
    if spectra.is_empty() {
        return Err("pFind requires at least one PF2 or RAW file".into());
    }
    for path in [bin, fasta, output]
        .into_iter()
        .chain(spectra.iter().map(PathBuf::as_path))
        .chain(xlink.map(|(path, _)| path))
    {
        if !path.is_absolute() {
            return Err(format!("Expected an absolute path: {}", path.display()).into());
        }
    }
    let parent = output.parent().ok_or("Missing search output parent")?;
    if parent.canonicalize()?.starts_with(bin.canonicalize()?) {
        return Err("Search output must be outside the pFind installation".into());
    }
    engine_path(bin)?;
    engine_path(output)?;
    nonempty(fasta)?;
    for executable in SEARCH_TOOLS {
        nonempty(&bin.join(executable))?;
    }
    let template = cli.with_file_name("pFind.cfg");
    let (mut find, auto_rev) = Template::load_search(&template)
        .map_err(|err| format!("pFind template {}: {err}", template.display()))?;
    let mut modifications = fs::read(bin.join("modification.ini"))?;
    if let Some((path, name)) = xlink {
        modifications = linker::extend(&mut find, &modifications, path, name)?;
    }
    let param = output.join("param");
    let result = output.join("result");
    let data = output.join("data");
    let runtime = output.join("runtime");
    fs::create_dir(output).map_err(|err| {
        format!(
            "pFind needs a new search directory {}: {err}",
            output.display()
        )
    })?;
    for dir in [&param, &result, &data, &runtime] {
        fs::create_dir(dir)?;
    }
    for name in ["aa.ini", "element.ini", "quant.ini", "enzyme.ini"] {
        copy(&bin.join(name), &runtime.join(name))?;
    }
    let modpath = runtime.join("modification.ini");
    fs::write(&modpath, modifications)?;
    nonempty(&modpath)?;
    let private_fasta = data.join("target.fasta");
    copy(fasta, &private_fasta)?;
    let inputs = prepare_spectra(bin, output, spectra, &find, &mut execute)?;
    find.inputs("datalist", "msms", &inputs)?;
    find.set("datalist", "msmstype", "PF2")?;
    find.set("file", "fastapath", engine_path(&private_fasta)?)?;
    find.set("file", "modpath", engine_path(&modpath)?)?;
    find.set("file", "outputpath", engine_path(&result)?)?;
    find.set("file", "outputname", "pFind")?;
    find.redirect("aapath", engine_path(&runtime.join("aa.ini"))?);
    let cfg = param.join("pFind.cfg");
    find.write(&cfg)?;
    fs::write(
        output.join("pFind.tsk"),
        "pFind Studio Task File, Format Version 3.0\r\n# pFind 3.0\r\n",
    )?;
    execute(bin, &runtime, "ACGen.exe", &cfg)?;
    let database = if auto_rev {
        data.join("target.fasta_td.fasta")
    } else {
        private_fasta
    };
    for file in [
        database.with_extension("pac"),
        database.with_extension("pde"),
        database,
    ] {
        nonempty(&file).map_err(|err| format!("ACGen output: {err}"))?;
    }
    let report = result.join(REPORT);
    if report.try_exists()? {
        return Err(format!("Unexpected {REPORT} before Searcher.exe").into());
    }
    execute(bin, &runtime, "Searcher.exe", &cfg)?;
    check_reports(&result)?;
    Ok(report)
}

fn prepare_spectra(
    bin: &Path,
    output: &Path,
    spectra: &[PathBuf],
    find: &Template,
    execute: &mut impl FnMut(&Path, &Path, &str, &Path) -> Result<()>,
) -> Result<Vec<PathBuf>> {
    let data = output.join("data");
    let runtime = output.join("runtime");
    let mut names = BTreeSet::new();
    let mut raw = Vec::new();
    let mut inputs = Vec::new();
    for path in spectra {
        nonempty(path)?;
        let name = path.file_name().ok_or("Missing spectrum filename")?;
        let target = data.join(name);
        let input = match path.extension().and_then(|ext| ext.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("raw") => {
                let stem = engine_path(Path::new(path.file_stem().unwrap()))?;
                let mode = find.value("param", "activation_type")?;
                let suffix = match mode {
                    "HCD-FTMS" => "HCDFT",
                    "HCD-ITMS" => "HCDIT",
                    "CID-FTMS" => "CIDFT",
                    "CID-ITMS" => "CIDIT",
                    "ETD-FTMS" => "ETDFT",
                    "EThcD-FTMS" => "EThcDFT",
                    "HCD-ASTMS" => "HCDAST",
                    _ => return Err(format!("Unsupported RAW activation type: {mode}").into()),
                };
                raw.push(target.clone());
                data.join(format!("{stem}_{suffix}.pf2"))
            }
            Some(ext) if ext.eq_ignore_ascii_case("pf2") => target.clone(),
            _ => return Err(format!("Expected PF2 or RAW: {}", path.display()).into()),
        };
        if !names.insert(engine_path(&input)?.to_ascii_lowercase()) {
            return Err(format!("Duplicate PF2 input: {}", input.display()).into());
        }
        copy(path, &target)?;
        inputs.push(input);
    }
    if !raw.is_empty() {
        for name in ["pParse.exe", "xtract_raw.exe"] {
            nonempty(&bin.join(name))?;
        }
        for resource in ["IPV.txt", "TrainingSet.txt"] {
            copy(&bin.join(resource), &runtime.join(resource))?;
        }
        let mut parse = Template::load(&bin.join("template/param/pParse.cfg"))?;
        parse.inputs("Basic Options", "data", &raw)?;
        parse.set("Advanced Options", "input_format", "raw")?;
        parse.set("Internal Switches", "output_pf", "1")?;
        for key in ["outputpath", "logfilepath"] {
            parse.redirect(key, engine_path(&data)?);
        }
        let cfg = output.join("param/pParse.cfg");
        parse.write(&cfg)?;
        execute(bin, &runtime, "pParse.exe", &cfg)?;
        for input in &inputs {
            nonempty(input).map_err(|err| format!("Missing PF2 after pParse: {err}"))?;
        }
    }
    Ok(inputs)
}

fn check_reports(result: &Path) -> Result<()> {
    for file in [REPORT, "pFind.spectra", "pFind.summary"] {
        nonempty(&result.join(file)).map_err(|err| format!("Searcher output: {err}"))?;
    }
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(b'\t')
        .from_path(result.join(REPORT))?;
    let headers = reader.headers()?;
    let columns = headers.iter().collect::<BTreeSet<_>>();
    if columns.len() != headers.len() {
        return Err(format!("Duplicate columns in {REPORT}").into());
    }
    for field in [
        "File_Name",
        "Sequence",
        "Modification",
        "Proteins",
        "Target/Decoy",
        "Q-value",
        "Final_Score",
    ] {
        if !columns.contains(field) {
            return Err(format!("Missing {field} in {REPORT}").into());
        }
    }
    Ok(())
}
