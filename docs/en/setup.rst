Setup
==========

If you use the Windows x64 installer, skip the source build and open ``pTermini-GUI.exe``.
Keep ``pTermini-GUI.exe``, ``pTermini.exe`` and ``pFind.cfg`` together in the installation folder.

Build from source
-----------------

On Windows x64, install stable Rust (MSVC toolchain with Cargo) and the
**Desktop development with C++** workload in Visual Studio Build Tools, including
the Windows SDK. Open PowerShell at the repository root containing ``gui`` and ``cli``:

.. code-block:: powershell

   cargo build --release --locked --manifest-path gui/Cargo.toml --target-dir target
   cargo build --release --locked --manifest-path cli/Cargo.toml --target-dir target
   .\target\release\pTermini.exe --help

Both builds use ``target\release``. Run the programs there or copy these three files together:

* ``pTermini-GUI.exe`` starts only the copy of ``pTermini.exe`` in its own folder.
* ``pTermini.exe`` builds the database and can also run directly from PowerShell.
* ``pFind.cfg`` is the template for new searches. The CLI build copies it from
  ``cli\pFind.cfg`` without overwriting an existing file.

Prepare offline annotations
---------------------------

Download FASTA and full JSON from the same UniProtKB query. Extract both files
to a writable folder. Keep the original FASTA headers and use the same base name:

.. code-block:: text

   D:\data\human.fasta
   D:\data\human.json

The FASTA provides sequences and the JSON supplies processing sites. Start with
the original target database, not an expanded database or one containing decoys.
For existing identifications, use the target FASTA from the original search.

The JSON can contain a single UniProtKB entry or a ``results`` array. pTermini
matches both accession and full sequence. It retains unmatched targets without
their UniProt annotations. If nothing matches, the run stops. Check the release
and replace both files together when updating the database.

If the matching JSON is missing
-------------------------------

pTermini works offline by default. Select another local JSON in the :doc:`GUI <gui>`
prompt or specify one on the :doc:`command line <cli>`. Only with explicit permission
does pTermini use the system ``curl.exe`` to query UniProt by public accession.
It sends no FASTA headers, sequences, files or spectra. After all batches succeed and
the annotations pass validation, it saves the JSON next to the FASTA under the
same base name for offline use.
