Code and data flow
====================================

``gui`` and ``cli`` are separate Rust projects. See :doc:`Setup <setup>` for the
build commands. The GUI collects settings and manages processes. The CLI builds
the database and writes the result files. The following steps trace ``run``.

From the GUI to the CLI
-----------------------

* ``gui/src/main.rs`` calls ``startup.rs`` to initialize the window and DirectX 12
  rendering. ``app.rs`` displays the form, network consent prompt, log and result.
* In ``gui/src/spec.rs``, ``Form::validate`` checks the inputs and assembles
  the ``run`` arguments. If the matching JSON is missing, the user's choice
  determines whether to call ``Spec::local`` or ``Spec::fetch`` or cancel.
* ``gui/src/process.rs`` starts the adjacent ``pTermini.exe`` with the program
  folder as its working directory. It manages child processes with a Windows
  Job Object and reads logs and the ``PTERMINI_FASTA=`` marker from standard error.
  **Completed** requires a successful exit, a valid marker and an existing file.

From the original database to candidate intervals
-------------------------------------------------

Paths here are relative to ``cli/src``.

1. **Prepare inputs.** ``main.rs`` dispatches ``run`` to ``workflow.rs``, which
   parses arguments, reserves output paths and creates ``INCOMPLETE``.
   ``input.rs`` parses FASTA and ``uniprot.rs`` matches accessions and full
   sequences. For an authorized download, ``workflow/fetch.rs`` constructs the
   queries. In ``workflow/fetch/``, ``pool.rs`` schedules concurrent requests
   and ``transfer.rs`` handles HTTP responses. The run folder holds
   ``original.target.fasta`` and ``snapshot.json``.
2. **Select a report.** ``workflow.rs`` skips pFind, imports a report or starts
   a search. Only a new search calls ``pfind_search.rs`` to copy spectra, run
   pParse if needed and invoke pFind. ``pfind_search/config.rs`` handles templates;
   ``pfind_search/linker.rs`` reads cross-linker definitions and generates modifications.
3. **Normalize evidence.** ``uniprot.rs`` converts precisely located processing
   features into intervals. For a report, ``pfind_import.rs`` remaps peptides to
   the original database, ``enzyme.rs`` checks cleavage boundaries and
   ``pfind_import/terminal.rs`` filters support by direction and endpoint.
   Each active importer writes ``normalized.boundaries.tsv`` and ``import_audit.tsv``
   in its own subfolder, ``uniprot`` or ``pfind``.

For a 300-residue parent, use one-based inclusive coordinates. A qualifying
non-enzymatic N terminus at residue 45 gives 45–300. A non-enzymatic C terminus
at 111 gives 1–111 and an inferred downstream interval of 112–300. This does
not mean a downstream peptide was observed. Independent cuts do not imply 45–111.

From evidence to output
-----------------------

``workflow.rs`` lists the selected evidence files in ``build.json``. ``model.rs``
defines the configuration, evidence and parent coordinate mappings. In ``lib.rs``,
``prepare`` validates intervals and merges identical candidate sequences while
retaining their source mappings. In ``output.rs``, ``write_build`` writes FASTA
and TSV files under ``database``.

``workflow.rs`` writes the run-level ``manifest.json``, finalizes the FASTA and
clears ``INCOMPLETE`` before emitting the result marker on standard error.
``main.rs`` prints the JSON summary on standard output. To trace a terminus,
find its ``evidence_id`` in the :ref:`result tables <run-results>` and look it up
in the corresponding ``import_audit.tsv``.

For :doc:`pFind evidence <pfind>`, ``run`` distinguishes upstream-filtered imports,
ordinary imports and new searches in ``workflow.rs``. It records the q-value
policy in ``pfind_q_value_policy``. The separate ``import-pfind --config`` command
uses ``max_engine_q_value`` from the configuration.

.. _docs-build:

Build the documentation locally
--------------------------------

Use Python 3.12. No Rust build is required. Run these PowerShell commands at the
repository root to keep the virtual environment and HTML outside the source tree:

.. code-block:: powershell

   $preview = Join-Path $env:TEMP 'pTermini-docs'
   python -m venv "$preview\venv"
   $python = "$preview\venv\Scripts\python.exe"
   & $python -m pip install -r docs/requirements.txt
   & $python docs/build.py "$preview\html"

Open ``$preview\html\index.html`` for English or ``$preview\html\zh\index.html``
for Chinese. The language switch opens the same page in the other language.
To share the offline manual, copy the entire ``html`` folder, not the ``doctrees`` cache.

``docs/build.py`` runs Sphinx with ``-W -n -E -a`` for both ``docs/en`` and
``docs/zh``. Both use ``docs/conf.py``, the same templates and images, and
separate search indexes. Warnings fail the build. The root ``.readthedocs.yaml``
uses the same script to build one site under ``$READTHEDOCS_OUTPUT/html``.
