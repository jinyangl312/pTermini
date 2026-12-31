Graphical interface (GUI) / 图形界面建库
============================================

English
+++++++

:ref:`跳至中文 <gui-zh>`

Double-click ``pTermini-GUI.exe`` on the Windows desktop. Set inputs on the left
and read the log and results on the right. The GUI runs ``pTermini.exe`` from its
own folder. It defaults to **Existing results**, which requires a pFind report.
The CLI defaults to UniProt alone.

.. figure:: images/existing-results.png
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

.. figure:: images/skip-pfind.png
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

Previous: :doc:`Setup <setup>` · Next: :doc:`Command line <cli>`

.. rst-class:: language-zh-CN

.. _gui-zh:

中文
+++++

:doc:`Back to English <gui>`

在 Windows 桌面双击 ``pTermini-GUI.exe``。左侧设置输入，右侧显示日志和结果。
界面调用同目录的 ``pTermini.exe`` 建库，默认选择 **Existing results**，需要提供已有的
pFind 报告。命令行默认只用 UniProt。

.. figure:: images/existing-results.png
   :alt: pTermini 默认界面，左侧选中 Existing results，右侧是 Run log 和 Output FASTA。
   :width: 100%

   初始界面：已有报告可用 **.spectra** 选文件，或用 **Folder** 选目录。

只用 UniProt 建库
----------------------

1. 在 **General** 中点击 **Browse**，选择 :ref:`准备好的原始 FASTA <setup-zh>`。
2. 在 **UniProt Annotation** 的 **Peptide Type** 下至少保留一项。
   默认四项全选。**Signal**、**Transit** 和 **Propeptide** 取切除段之后的序列；
   **Chain** 同时考虑从链起点到蛋白末端的序列和精确链区间，不拼接不同链。
3. 在 **pFind Annotation** 中改选 **Skip pFind**。报告和端点筛选控件随即隐藏。
   若要导入报告或启动新搜索，请参阅 :ref:`可选的 pFind 证据 <pfind-zh>`。

.. figure:: images/skip-pfind.png
   :alt: 左侧输入区中 Peptide Type 四项全选，已切换至 Skip pFind，报告和筛选控件已隐藏。

   只使用 UniProt 时的左侧设置。

启动和查看结果
-------------------

点击左下角的 **Start**。若 FASTA 旁已有同名 JSON，程序直接读取它。
若出现 **Fetch annotations from UniProt?**，按需要选择：

* **Use local JSON…**：选定已有的注释文件后离线启动。
* **Fetch and start**：允许查询公共蛋白编号，下载注释后继续。
* **Cancel**：返回设置，不启动本次任务。

在 **Run log** 中查看进度。状态为 **Completed** 时，**Output FASTA** 显示本次新库路径。
点击 **Open result folder** 打开所在目录，按 :ref:`结果说明 <run-results-zh>` 查找任务记录。
**Export log** 可另存界面保留的日志。

若要中止，点 **Stop build** 再选 **Stop now**。已写出的文件可能保留，请勿当作成功结果。
若窗口无法显示，可在程序目录运行 ``.\pTermini-GUI.exe --software``；
没有交互式桌面时请用 :ref:`命令行 <cli-zh>`。

上一页：:ref:`准备工作 <setup-zh>` · 下一页：:ref:`命令行 <cli-zh>`
