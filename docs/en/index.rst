pTermini documentation
============================================

pTermini uses UniProt processing annotations and optional Open-pFind identifications
to add candidate N termini, C termini and mature chains to a protein database.
The expanded FASTA retains the original sequences and includes each new sequence
only once. pTermini does not generate decoys or estimate false discovery rates.

.. container:: routes

   .. container:: user-route

      **User guide**

      :doc:`Prepare programs and inputs <setup>`

      :doc:`Graphical interface (GUI) <gui>`

      :doc:`Command line (CLI) <cli>`

      :doc:`Optional pFind evidence <pfind>`

   .. container:: dev-route

      **Developer guide**

      :doc:`Code and data flow <developer>`

      :ref:`Build the documentation <docs-build>`

      Follow a run from the Windows interface through the command line to the output files.

.. tip::

   **Using UniProt alone?** Select **Skip pFind** in the GUI. The GUI normally expects an existing report and starts the CLI in the same folder. In PowerShell, the CLI uses UniProt alone by default. Neither route requires a pFind installation.

.. toctree::
   :caption: User guide
   :hidden:

   setup
   gui
   cli
   pfind

.. toctree::
   :caption: Developer guide
   :hidden:

   developer
