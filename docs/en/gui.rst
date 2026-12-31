Graphical interface (GUI)
==================================================

Double-click ``pTermini-GUI.exe`` on the Windows desktop. Set inputs on the left
and read the log and results on the right. The GUI runs ``pTermini.exe`` from its
own folder. It defaults to **Existing results**, which requires a pFind report.
The CLI defaults to UniProt alone.

.. figure:: ../images/existing-results.png
   :alt: Existing results is selected on the left. Run log and Output FASTA are on the right.
   :width: 100%

   Default view. Choose **.spectra** for a report file or **Folder** for a directory.

Build with UniProt alone
------------------------

1. Under **General**, click **Browse** and select the :doc:`original FASTA <setup>`.
2. Under **UniProt Annotation**, leave at least one **Peptide Type** selected.
   All four are on by default. **Signal**, **Transit** and **Propeptide** retain
   the sequence after the excised segment. **Chain** considers both the sequence
   from the chain start to the protein C terminus and the exact chain interval.
   It does not join separate chains.
3. Under **pFind Annotation**, select **Skip pFind**. The report and terminal
   filter controls disappear. To import a report or run a new search instead,
   see :doc:`pFind evidence <pfind>`.

.. figure:: ../images/skip-pfind.png
   :alt: All four peptide types and Skip pFind are selected. No report or filter controls are shown.

   Left panel for a UniProt-only run.

Start the build and check the result
-------------------------------------

Click **Start** at the bottom left. pTermini reads the JSON with the same base
name next to the FASTA. If **Fetch annotations from UniProt?** appears, choose:

* **Use local JSON…** to select an existing annotation file and start offline.
* **Fetch and start** to query UniProt by public accession and continue after download.
* **Cancel** to return to the settings without starting this run.

Follow progress in **Run log**. When the status is **Completed**, **Output FASTA**
shows the new database path. Click **Open result folder** to open its folder and
see :ref:`how to locate the run records <run-results>`. **Export log** saves the
log retained by the GUI.

To stop, click **Stop build**, then **Stop now**. Files already written may remain;
do not use them as a completed result. If the window does not appear, try
``.\pTermini-GUI.exe --software`` in the program folder. Without an interactive
desktop, use the :doc:`CLI <cli>`.
