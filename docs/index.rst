pTermini documentation / pTermini 文档
=======================================

English
+++++++

:ref:`跳至中文 <index-zh>`

pTermini uses UniProt processing annotations and optional Open-pFind identifications
to add candidate N termini, C termini and mature chains to a protein database.
The expanded FASTA retains the original sequences and includes each new sequence
only once. pTermini does not generate decoys or estimate false discovery rates.

User guide
----------

1. :doc:`Prepare the programs and input files <setup>`. UniProt alone requires no pFind installation.
2. Choose the :doc:`Windows graphical interface (GUI) <gui>` or the :doc:`command line (CLI) <cli>`
   in PowerShell. The GUI starts the CLI in the same folder. By default the GUI expects
   an existing pFind report, whereas the CLI uses UniProt alone.
3. Optionally, :doc:`add pFind evidence <pfind>` from an existing report or a new search.

Developer guide
---------------

Explore the :doc:`code and data flow <developer>` or :ref:`build the documentation locally <docs-build>`.

.. rst-class:: language-zh-CN

.. _index-zh:

中文
+++++

:doc:`Back to English <index>`

pTermini 根据 UniProt 加工注释和可选的 Open-pFind 鉴定结果，
为原始蛋白库补充 N 端、C 端和成熟链候选序列。输出的 FASTA 保留原始序列，
相同的新增序列只写一次。程序不生成 decoy，也不估计错误发现率。

用户指南
----------

1. 先 :ref:`准备程序和输入文件 <setup-zh>`。只用 UniProt 时不需要安装 pFind。
2. 在 Windows 桌面使用 :ref:`图形界面（GUI）<gui-zh>`，或在 PowerShell 中使用
   :ref:`命令行（CLI）<cli-zh>`。图形界面调用同目录的命令行程序建库。
   界面默认需要已有的 pFind 报告，命令行则默认只用 UniProt。
3. 如需 :ref:`加入 pFind 证据 <pfind-zh>`，可以导入已有报告或启动新搜索。

开发者指南
------------

了解 :ref:`核心代码与数据流 <developer-zh>`，或在 :ref:`本地构建文档 <docs-build-zh>`。

.. toctree::
   :caption: User guide / 用户指南
   :hidden:

   setup
   gui
   cli
   pfind

.. toctree::
   :caption: Developer guide / 开发者指南
   :hidden:

   developer
