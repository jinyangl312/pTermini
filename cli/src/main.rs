use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

const HELP: &str = concat!(
    "pTermini ",
    env!("CARGO_PKG_VERSION"),
    " - target FASTA expansion

Usage:
  pTermini.exe run --fasta ORIGINAL.fasta [--uniprot SNAPSHOT.json] [--fetch-uniprot] [--out DIR]
  pTermini.exe run --uniprot SNAPSHOT.json --out DIR
  Options for both run forms:
      [--types signal,transit,propeptide,chain]
      [--pfind-result REPORT_OR_DIR | --pfind-bin BIN --spectra FILE [--spectra FILE ...]]
      [--filter default|scans|near60|all|mono-loop|LIST] [--xlink-ini FILE --linker NAME]
  pTermini.exe validate --config CONFIG.json
  pTermini.exe build --config CONFIG.json
  pTermini.exe import-uniprot --config IMPORT.json
  pTermini.exe import-pfind --config IMPORT.json
  pTermini.exe --help
  pTermini.exe --version

run: prefer explicit --uniprot, then <stem>.json next to the FASTA. Offline by default.
Only --fetch-uniprot with a missing local snapshot queries https://rest.uniprot.org
in batches of up to 50 public accessions, never sequences or headers. Up to 4 batches
run concurrently; transient failures get up to 3 retries. Progress counts completed
batches. Saves <stem>.json only after all batches and snapshot validation succeed.
Without --fasta, build original targets from UniProt. --out DIR must be new or empty.
Without --out, write <stem>.expanded.target.fasta and <stem>.pTermini/ next to the
original FASTA, numbering both on conflict. With --out: DIR/database/expanded.target.fasta.
UniProt v3: specify any nonempty comma-separated subset of the four types (default: all).
pFind is off by default. Import a .spectra file, result directory or task directory,
or start a new search on the original targets with --pfind-bin and PF2 or RAW files.
New searches read pFind.cfg beside pTermini.exe each time (built-in defaults if absent).
Defaults: Carbamidomethyl[C] fixed, Oxidation[M] variable. Edit the template to change them.
pFind v4: target, finite Q-value in [0,1], remapped strictly semi-enzymatic hits.
run --pfind-result: if the selected file is pFind-Filtered.spectra (case-insensitive),
keep the project's filtering without another Q-value cutoff. Other reports and all
--pfind-bin searches require Q-value <= 0.01. import-pfind honors max_engine_q_value.
Non-enzymatic N yields [s,L]; non-enzymatic C yields [1,e] and inferred [e+1,L].
--filter requires pFind. Combine scans,near60,mono-loop with commas (OR):
  scans      >=2 distinct (raw,scan) per parent, direction and observed endpoint
  near60     direct N only, one-based start <=60; never applies to C
  mono-loop  any eligible PSM at that endpoint with the selected mono/loop marker
  default    scans OR near60 (v4); all keeps every eligible semi-enzymatic hit
mono-loop requires --xlink-ini FILE and --linker NAME in either pFind mode.
Only new searches may use this pair without mono-loop, for search modifications alone.
Progress and warnings go to stderr and run.log; stdout is the final JSON on success.
Success: stderr includes PTERMINI_FASTA=<absolute path>; JSON expanded_fasta matches.

The four --config commands never launch a search. Paths are relative to the config file.
Build requires a new directory with an existing parent. pTermini does not estimate FDR.
"
);

fn run() -> ptermini::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.as_slice() == ["--help"]
        || args.as_slice() == ["-h"]
        || args.as_slice() == ["run", "--help"]
        || args.as_slice() == ["run", "-h"]
    {
        print!("{HELP}");
        return Ok(());
    }
    if args.as_slice() == ["--version"] {
        println!("pTermini {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.first().is_some_and(|command| command == "run") {
        let summary = ptermini::workflow::run(&args[1..], ptermini::pfind_search::search)?;
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(());
    }
    if args.len() != 3
        || !["validate", "build", "import-uniprot", "import-pfind"].contains(&args[0].as_str())
        || args[1] != "--config"
    {
        return Err("Invalid arguments. See pTermini.exe --help for usage.".into());
    }
    if args[0] == "import-uniprot" {
        let summary = ptermini::uniprot::import(Path::new(&args[2]))?;
        println!("{}", serde_json::to_string_pretty(&summary)?);
        eprintln!(
            "UniProt import completed; only exact {} features enabled. No search performed.",
            summary.enabled_feature_types.join("/")
        );
        return Ok(());
    }
    if args[0] == "import-pfind" {
        let summary = ptermini::pfind_import::import(Path::new(&args[2]))?;
        println!("{}", serde_json::to_string_pretty(&summary)?);
        eprintln!(
            "pFind report import completed. Original q-values preserved; positions remapped from FASTA. No search performed."
        );
        return Ok(());
    }
    let start = Instant::now();
    let prepared = ptermini::prepare(Path::new(&args[2]))?;
    if args[0] == "build" {
        ptermini::output::write_build(&prepared, start.elapsed())?;
    }
    println!("{}", serde_json::to_string_pretty(&prepared.summary)?);
    eprintln!(
        "{} completed. {} evidence rows rejected; see rejected.tsv after build. No search performed.",
        args[0], prepared.summary.rejected_evidence_rows
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pTermini error: {error}");
            ExitCode::from(2)
        }
    }
}
