use crate::pfind_import::BoundaryPolicy;
use crate::{Result, output, pfind_import, pfind_search, prepare, sha256, uniprot};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf, absolute};
use std::time::Instant;

mod fetch;

const FILTERED_REPORT: &str = "pFind-Filtered.spectra";

pub type Search = fn(&Path, &Path, &[PathBuf], &Path, Option<(&Path, &str)>) -> Result<PathBuf>;

#[derive(Serialize)]
struct Task {
    uniprot: PathBuf,
    fetch_uniprot: bool,
    fasta: Option<PathBuf>,
    out: PathBuf,
    expanded_fasta: PathBuf,
    types: Vec<String>,
    pfind: Pfind,
    boundary_policy: Option<BoundaryPolicy>,
}

#[derive(Serialize)]
struct Linker {
    xlink_ini: PathBuf,
    linker: String,
    xlink_sha256: String,
    #[serde(skip)]
    contents: Vec<u8>,
}

#[derive(Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
enum Pfind {
    Off,
    Import {
        report: PathBuf,
        #[serde(flatten)]
        xlink: Option<Linker>,
    },
    Search {
        bin: PathBuf,
        spectra: Vec<PathBuf>,
        #[serde(flatten)]
        xlink: Option<Linker>,
    },
}

impl Pfind {
    fn xlink(&self) -> Option<&Linker> {
        match self {
            Self::Off => None,
            Self::Search { xlink, .. } | Self::Import { xlink, .. } => xlink.as_ref(),
        }
    }
}

fn input_file(path: &Path, role: &str) -> Result<PathBuf> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("Cannot open {role} {}: {error}", path.display()))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(format!("{role} requires a nonempty file: {}", path.display()).into());
    }
    Ok(absolute(path)?)
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

fn report_file(path: &Path) -> Result<PathBuf> {
    if !has_extension(path, "spectra") {
        return Err(format!("Expected a .spectra report: {}", path.display()).into());
    }
    input_file(path, "pFind report")
}

fn resolve_report(path: &Path) -> Result<PathBuf> {
    if !path.is_dir() {
        return report_file(path);
    }
    let mut reports = Vec::new();
    for directory in [path.to_owned(), path.join("result")] {
        if !directory.try_exists()? {
            continue;
        }
        for entry in fs::read_dir(directory)? {
            let file = entry?.path();
            if has_extension(&file, "spectra") && file.is_file() {
                reports.push(file);
            }
        }
    }
    for preferred in [FILTERED_REPORT, "pFind.spectra"] {
        let matches = |file: &PathBuf| {
            file.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(preferred))
        };
        if reports.iter().any(matches) {
            reports.retain(matches);
            break;
        }
    }
    match reports.as_slice() {
        [report] => report_file(report),
        [] => Err(format!(
            "No .spectra report in {} or its result directory",
            path.display()
        )
        .into()),
        _ => Err("Ambiguous pFind reports; specify one .spectra file with --pfind-result".into()),
    }
}

fn present(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn annotations(path: Option<&str>, fasta: Option<&Path>, fetch: bool) -> Result<(PathBuf, bool)> {
    if fetch && fasta.is_none() {
        return Err("--fetch-uniprot requires --fasta".into());
    }
    if let Some(path) = path {
        return Ok((input_file(Path::new(path), "--uniprot")?, false));
    }
    let path = fasta
        .ok_or("Supply --fasta or --uniprot with --out")?
        .with_extension("json");
    if present(&path)? {
        return Ok((input_file(&path, "local UniProt JSON")?, false));
    }
    if !fetch {
        return Err(format!(
            "No local UniProt annotations found. Provide {}, use --uniprot FILE, or explicitly allow public accession queries with --fetch-uniprot.",
            path.display()
        )
        .into());
    }
    Ok((path, true))
}

fn reserve_output(out: Option<PathBuf>, fasta: Option<&Path>) -> Result<(PathBuf, PathBuf)> {
    if let Some(out) = out {
        fs::create_dir_all(&out)?;
        if fs::read_dir(&out)?.next().transpose()?.is_some() {
            return Err(format!("--out must be new or empty: {}", out.display()).into());
        }
        let expanded = out.join("database").join("expanded.target.fasta");
        return Ok((out, expanded));
    }
    let fasta = fasta.ok_or("--out is required without --fasta")?;
    for number in 1..=u32::MAX {
        let prefix = if number == 1 {
            String::new()
        } else {
            format!("{number}.")
        };
        let out = fasta.with_extension(format!("{prefix}pTermini"));
        let expanded = fasta.with_extension(format!("{prefix}expanded.target.fasta"));
        if present(&expanded)? {
            continue;
        }
        match fs::create_dir(&out) {
            Ok(()) => return Ok((out, expanded)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("Cannot reserve {}: {error}", out.display()).into()),
        }
    }
    Err("No free pTermini output name".into())
}

fn prepare_task(args: &[String]) -> Result<Task> {
    let mut options = BTreeMap::new();
    let mut spectra = Vec::new();
    let mut fetch = false;
    let mut args = args.iter().map(String::as_str);
    while let Some(flag) = args.next() {
        if flag == "--fetch-uniprot" {
            if fetch {
                return Err("Duplicate option: --fetch-uniprot".into());
            }
            fetch = true;
            continue;
        }
        let value = args
            .next()
            .filter(|value| !value.starts_with("--") && !value.trim().is_empty())
            .ok_or_else(|| format!("Missing value for {flag}"))?;
        match flag {
            "--spectra" => spectra.push(value),
            "--uniprot" | "--fasta" | "--out" | "--types" | "--pfind-result" | "--pfind-bin"
            | "--xlink-ini" | "--linker" | "--filter" => {
                if options.insert(flag, value).is_some() {
                    return Err(format!("Duplicate option: {flag}").into());
                }
            }
            _ => return Err(format!("Unknown run option: {flag}").into()),
        }
    }
    let out = options.remove("--out").map(absolute).transpose()?;
    let types: Vec<_> = options
        .remove("--types")
        .unwrap_or(uniprot::ALL_TYPES)
        .split(',')
        .map(|kind| kind.trim().to_owned())
        .collect();
    uniprot::feature_names(&types)?;
    let result = options.remove("--pfind-result");
    let bin = options.remove("--pfind-bin");
    let ini = options.remove("--xlink-ini");
    let linker = options.remove("--linker");
    let filter = options.remove("--filter");
    if result.is_some() && bin.is_some() {
        return Err("--pfind-result and --pfind-bin are mutually exclusive".into());
    }
    if (bin.is_some() && spectra.is_empty()) || (bin.is_none() && !spectra.is_empty()) {
        return Err("--pfind-bin and one or more --spectra must be used together".into());
    }
    let boundary_policy = match (result.is_some() || bin.is_some(), filter) {
        (false, None) => None,
        (false, Some(_)) => return Err("--filter requires pFind import or search".into()),
        (true, value) => Some(BoundaryPolicy::from_filter(value.unwrap_or("default"))?),
    };
    let use_marker = boundary_policy.is_some_and(BoundaryPolicy::uses_marker);
    let xlink = match (ini, linker) {
        (None, None) if !use_marker => None,
        (Some(path), Some(name)) if bin.is_some() || use_marker => {
            if name.contains(char::is_control) {
                return Err("Invalid --linker name".into());
            }
            let xlink_ini = input_file(Path::new(path), "--xlink-ini")?;
            let contents = fs::read(&xlink_ini)?;
            pfind_search::marker_names(&xlink_ini, name)?;
            if fs::read(&xlink_ini)? != contents {
                return Err("--xlink-ini changed during validation".into());
            }
            Some(Linker {
                xlink_ini,
                linker: name.to_owned(),
                xlink_sha256: sha256(&contents),
                contents,
            })
        }
        (Some(_), Some(_)) => {
            return Err("Linker options require a new search or mono-loop filtering".into());
        }
        _ => {
            return Err(
                "Provide both --xlink-ini and --linker for mono-loop or search modifications"
                    .into(),
            );
        }
    };
    let fasta = options
        .remove("--fasta")
        .map(|path| input_file(Path::new(path), "--fasta"))
        .transpose()?;
    let (uniprot, fetch_uniprot) =
        annotations(options.remove("--uniprot"), fasta.as_deref(), fetch)?;
    let pfind = if let Some(path) = result {
        Pfind::Import {
            report: resolve_report(Path::new(path))?,
            xlink,
        }
    } else if let Some(bin) = bin {
        let bin = absolute(bin)?;
        let location = out.as_ref().or(fasta.as_ref());
        if !bin.is_dir() || location.is_some_and(|path| path.starts_with(&bin)) {
            return Err("--pfind-bin must be a directory and must not contain --out".into());
        }
        let mut files = Vec::new();
        for name in spectra {
            let file = input_file(Path::new(name), "--spectra")?;
            if !has_extension(&file, "pf2") && !has_extension(&file, "raw") {
                return Err("--spectra accepts only PF2 or RAW files".into());
            }
            if files.contains(&file) {
                return Err(format!("Duplicate --spectra file: {name}").into());
            }
            files.push(file);
        }
        Pfind::Search {
            bin,
            spectra: files,
            xlink,
        }
    } else {
        Pfind::Off
    };
    let (out, expanded_fasta) = reserve_output(out, fasta.as_deref())?;
    Ok(Task {
        uniprot,
        fetch_uniprot,
        fasta,
        out,
        expanded_fasta,
        types,
        pfind,
        boundary_policy,
    })
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn save_json(path: PathBuf, data: &impl Serialize) -> Result<PathBuf> {
    write_new(&path, &serde_json::to_vec_pretty(data)?)?;
    Ok(path)
}

fn progress(log: &mut File, message: &str) -> Result<()> {
    writeln!(log, "{message}")?;
    eprintln!("{message}");
    Ok(())
}

#[cfg(windows)]
fn move_new(staged: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let from = wide(staged);
    let to = wide(destination);
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn move_new(staged: &Path, destination: &Path) -> io::Result<()> {
    fs::hard_link(staged, destination)?;
    fs::remove_file(staged)
}

fn publish_new(staged: &Path, destination: &Path) -> Result<()> {
    move_new(staged, destination).map_err(|error| {
        format!(
            "Cannot publish {} without overwriting: {error}",
            destination.display()
        )
        .into()
    })
}

fn cache_snapshot(task: &Task, source: &[u8]) -> Result<()> {
    let staged = if task.uniprot.parent() == task.out.parent() {
        task.out.join("download.tmp")
    } else {
        task.uniprot
            .with_extension(format!("json.{}.tmp", std::process::id()))
    };
    write_new(&staged, source)?;
    if let Err(error) = publish_new(&staged, &task.uniprot) {
        let _ = fs::remove_file(staged);
        if !fs::read(&task.uniprot).is_ok_and(|existing| existing == source) {
            return Err(error);
        }
    }
    Ok(())
}

fn execute(
    task: &Task,
    search: Search,
    log: &mut File,
    request: &fetch::Request<'_>,
) -> Result<Value> {
    let out = &task.out;
    save_json(out.join("run.json"), task)?;
    let checking = "Checking UniProt and original target FASTA";
    if task.fetch_uniprot && io::stderr().is_terminal() {
        writeln!(log, "{checking}")?;
    } else {
        progress(log, checking)?;
    }
    let supplied = task.fasta.as_ref().map(fs::read).transpose()?;
    let source = if task.fetch_uniprot {
        fetch::download(supplied.as_deref().ok_or("Missing FASTA")?, log, request)?
    } else {
        fs::read(&task.uniprot)?
    };
    let uniprot::Original {
        bytes: original,
        matched_entries: matched,
        matched_targets,
        targets,
    } = uniprot::original_fasta(&source, supplied).map_err(|error| {
        if task.fetch_uniprot {
            format!("Downloaded UniProt annotations failed validation; not cached: {error}")
        } else {
            format!("Invalid UniProt input {}: {error}", task.uniprot.display())
        }
    })?;
    if matched_targets != targets {
        progress(
            log,
            &format!(
                "Warning: only {matched_targets}/{targets} FASTA targets matched UniProt by accession and full sequence; all original targets retained"
            ),
        )?;
    }
    let snapshot = out.join("snapshot.json");
    let fasta = out.join("original.target.fasta");
    write_new(&snapshot, &source)?;
    write_new(&fasta, &original)?;
    if task.fetch_uniprot {
        cache_snapshot(task, &source)?;
        progress(
            log,
            &format!("Saved UniProt annotations: {}", task.uniprot.display()),
        )?;
    }
    let fasta_hash = sha256(&original);
    let json_hash = sha256(&source);
    drop(original);
    drop(source);
    progress(
        log,
        &format!("Matched {matched} UniProt entries; original FASTA SHA256 {fasta_hash}"),
    )?;
    let ini = out.join("xlink.ini");
    let selected = task.pfind.xlink();
    if let Some(definition) = selected {
        write_new(&ini, &definition.contents)?;
    }
    let report = match &task.pfind {
        Pfind::Off => None,
        Pfind::Import { report, .. } => Some(report.clone()),
        Pfind::Search { bin, spectra, .. } => {
            let directory = out.join("search");
            progress(
                log,
                &format!("Starting pFind search: {}", directory.display()),
            )?;
            let result = search(
                bin,
                &fasta,
                spectra,
                &directory,
                selected.map(|definition| (ini.as_path(), definition.linker.as_str())),
            )?;
            let report = report_file(&result)?;
            if !report
                .canonicalize()?
                .starts_with(directory.canonicalize()?)
            {
                return Err("Search returned a report outside this task's search directory".into());
            }
            if sha256(&fs::read(&fasta)?) != fasta_hash
                || sha256(&fs::read(&snapshot)?) != json_hash
                || selected.is_some_and(|definition| {
                    !fs::read(&ini).is_ok_and(|data| data == definition.contents)
                })
            {
                return Err("Input snapshot changed during search".into());
            }
            Some(report)
        }
    };
    progress(
        log,
        &format!("Importing UniProt v3: {}", task.types.join(",")),
    )?;
    let annotation = save_json(
        out.join("uniprot.json"),
        &json!({
            "schema_version": 3, "fasta": fasta, "uniprot_json": snapshot,
            "out_dir": "uniprot", "feature_types": task.types
        }),
    )?;
    let annotations = uniprot::import(&annotation)?;
    let skipped = annotations.skipped_missing_sequence;
    if skipped != 0 {
        progress(
            log,
            &format!(
                "Warning: skipped {skipped} UniProt annotations without sequence.value; original FASTA targets retained. See uniprot/manifest.json"
            ),
        )?;
    }
    let usable = annotations.json_entries - skipped;
    if matched != usable {
        progress(
            log,
            &format!("Warning: only {matched}/{usable} UniProt entries with sequences matched"),
        )?;
    }
    if annotations.accepted_evidence_rows == 0 {
        progress(
            log,
            "Warning: no UniProt evidence passed; see uniprot/import_audit.tsv",
        )?;
    }
    let mut evidence = vec!["uniprot/normalized.boundaries.tsv"];
    let mut pfind = None;
    let mut pfind_q_value_policy = None;
    if let Some(report) = &report {
        let (mode, max_engine_q_value) = if matches!(task.pfind, Pfind::Import { .. })
            && report
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(FILTERED_REPORT))
        {
            ("upstream_filtered", 1.0)
        } else {
            ("run_threshold", 0.01)
        };
        pfind_q_value_policy =
            Some(json!({"mode": mode, "max_engine_q_value": max_engine_q_value}));
        progress(log, &format!("Importing pFind v4: {}", report.display()))?;
        progress(
            log,
            &format!("pFind Q-value policy: {mode} (max_engine_q_value={max_engine_q_value})"),
        )?;
        let mut settings = json!({
            "schema_version": 4, "fasta": fasta, "expected_fasta_sha256": fasta_hash,
            "spectra": report, "out_dir": "pfind", "boundary_policy": task.boundary_policy,
            "parent_scan_rescue": false, "enzyme_rule": "Trypsin KR _ C",
            "max_engine_q_value": max_engine_q_value, "il_equivalent": true,
            "allow_initial_methionine_removal": true, "require_enzymatic_c_terminus": true,
            "max_mappings_per_sequence": 100000, "discovery_group": "pTermini-run"
        });
        if task
            .boundary_policy
            .is_some_and(BoundaryPolicy::uses_marker)
        {
            let definition = selected.ok_or("Missing mono-loop linker")?;
            settings["xlink_ini"] = json!(ini);
            settings["linker"] = json!(definition.linker);
        }
        let config = save_json(out.join("pfind.json"), &settings)?;
        let summary = pfind_import::import_report(&config, true)?;
        if summary.accepted_boundary_evidence_rows == 0 {
            progress(
                log,
                "Warning: no pFind boundaries passed; see pfind/import_audit.tsv",
            )?;
        }
        if annotations.accepted_evidence_rows != 0 || summary.accepted_boundary_evidence_rows != 0 {
            evidence.push("pfind/normalized.boundaries.tsv");
        }
        pfind = Some(summary);
    }
    progress(log, "Building target database v2")?;
    let build = save_json(
        out.join("build.json"),
        &json!({
            "schema_version": 2, "fasta": fasta, "out_dir": "database", "evidence_tsv": evidence
        }),
    )?;
    let start = Instant::now();
    let prepared = prepare(&build)?;
    let expected = annotations.accepted_evidence_rows
        + pfind
            .as_ref()
            .map_or(0, |summary| summary.accepted_boundary_evidence_rows);
    if prepared.summary.accepted_evidence_rows != expected
        || prepared.summary.rejected_evidence_rows != 0
    {
        return Err("Build did not accept exactly the normalized evidence from this run".into());
    }
    if prepared.summary.added_fasta_entries == 0 {
        progress(
            log,
            "Warning: no new FASTA entries; only the original targets remain",
        )?;
    }
    output::write_build(&prepared, start.elapsed())?;
    Ok(json!({
        "operation": "run", "software_version": env!("CARGO_PKG_VERSION"),
        "original_fasta_sha256": fasta_hash, "uniprot_json_sha256": json_hash,
        "matched_uniprot_entries": matched, "uniprot": annotations, "pfind": pfind,
        "matched_fasta_entries": matched_targets, "fasta_entries": targets,
        "pfind_report": report, "pfind_q_value_policy": pfind_q_value_policy,
        "expanded_fasta": task.expanded_fasta, "summary": prepared.summary
    }))
}

pub fn run(args: &[String], search: Search) -> Result<Value> {
    run_with(args, search, &fetch::request)
}

fn run_with(args: &[String], search: Search, request: &fetch::Request<'_>) -> Result<Value> {
    let task = prepare_task(args)?;
    let out = &task.out;
    let marker = out.join("INCOMPLETE");
    let mut staged = File::create_new(&marker)?;
    let mut log = File::create_new(out.join("run.log"))?;
    let result = execute(&task, search, &mut log, request).and_then(|manifest| {
        let built = input_file(
            &out.join("database").join("expanded.target.fasta"),
            "built database",
        )?;
        if built != task.expanded_fasta {
            io::copy(&mut File::open(&built)?, &mut staged)?;
            staged.sync_all()?;
        }
        drop(staged);
        save_json(out.join("manifest.json"), &manifest)?;
        log.sync_all()?;
        if built == task.expanded_fasta {
            fs::remove_file(&marker)?;
        } else {
            publish_new(&marker, &task.expanded_fasta)?;
        }
        let path = task.expanded_fasta.display();
        let completed = format!("Run completed: {path}\nPTERMINI_FASTA={path}");
        let _ = writeln!(log, "{completed}");
        eprintln!("{completed}");
        Ok(manifest)
    });
    if let Err(error) = &result {
        let _ = writeln!(log, "ERROR: {error}");
    }
    result
}
