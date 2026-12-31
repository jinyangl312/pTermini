Command line (CLI)
====================================

First run
---------

Place ``human.fasta`` and ``human.json`` together as described in :doc:`Setup <setup>`.
Open PowerShell in the folder containing ``pTermini.exe`` and replace the example path:

.. code-block:: powershell

   .\pTermini.exe run --fasta "D:\data\human.fasta"

This command reads ``D:\data\human.json`` and uses all four UniProt annotation
types. It neither connects to UniProt nor runs pFind. Unlike the GUI, the CLI
does not expect a pFind report by default. To use only signal peptides and mature
chains, append ``--types 'signal,chain'``. The choices are ``signal``, ``transit``,
``propeptide`` and ``chain``.

If the JSON is elsewhere or has not been downloaded, choose one of these alternatives:

* Specify a local JSON. It takes precedence over the file next to the FASTA:

  .. code-block:: powershell

     .\pTermini.exe run --fasta D:\data\human.fasta --uniprot D:\annotations\entries.json

* Allow a UniProt query only if the matching JSON is missing:

  .. code-block:: powershell

     .\pTermini.exe run --fasta D:\data\human.fasta --fetch-uniprot

.. _run-results:

Check the result and trace its source
-------------------------------------

Check that ``$LASTEXITCODE`` is ``0``. On success, ``expanded_fasta`` in the JSON
summary on standard output and the ``PTERMINI_FASTA=`` line on standard error
point to the same file.

By default the expanded FASTA and run folder appear next to the input FASTA.
If either name is taken, both receive the same number, for example
``human.2.expanded.target.fasta`` and ``human.2.pTermini``. Use the paths
reported for the current run. Key files include:

.. code-block:: text

   D:\data\human.expanded.target.fasta
   D:\data\human.pTermini\
       run.json
       run.log
       manifest.json
       database\entries.tsv
       database\evidence.tsv

* ``run.json`` records the parameters, ``run.log`` the progress and warnings,
  and ``manifest.json`` the results.
* Look up the ``entry_id`` in ``database\entries.tsv`` for parent proteins and
  start and end coordinates. Use the same ID in ``database\evidence.tsv`` to find the evidence.
* To set the run folder, append ``--out D:\runs\task01``. The folder must be new
  or empty. The result is ``D:\runs\task01\database\expanded.target.fasta``;
  no extra FASTA is written next to the original.

.. warning::

   Stopped or failed runs can leave partial files. If the run folder contains
   ``INCOMPLETE``, do not use the result even if ``manifest.json`` exists.

See :doc:`pFind evidence <pfind>` to include identifications. Run ``.\pTermini.exe --help``
for the full list of options.
