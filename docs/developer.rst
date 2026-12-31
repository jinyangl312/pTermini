Code and data flow / 核心代码与数据流
=========================================

English
+++++++

:ref:`跳至中文 <developer-zh>`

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
   & $python -m sphinx -W -n -E -a -b html -d "$preview\doctrees" docs "$preview\html"

Open ``$preview\html\index.html``. With ``-W``, warnings fail the build.
Read the Docs uses ``.readthedocs.yaml`` at the repository root to install the
same dependencies and build HTML from ``docs/index.rst`` using ``docs/conf.py``.

Previous: :doc:`Optional pFind evidence <pfind>` · :doc:`Home <index>`

.. rst-class:: language-zh-CN

.. _developer-zh:

中文
+++++

:doc:`Back to English <developer>`

``gui`` 和 ``cli`` 是独立的 Rust 工程，构建命令见 :ref:`准备工作 <setup-zh>`。
GUI 负责收集参数和管理进程，建库与结果文件写入由 CLI 完成。下文以 ``run`` 为主线。

从界面到命令行
--------------------

* ``gui/src/main.rs`` 进入 ``startup.rs``，初始化窗口和 DirectX 12 渲染。
  ``app.rs`` 显示表单、联网确认框、运行日志和结果。
* ``gui/src/spec.rs`` 中的 ``Form::validate`` 检查输入，将选择转换成 ``run`` 参数列表。
  若缺少同名 JSON，界面根据用户选择调用 ``Spec::local`` 或 ``Spec::fetch``，也可取消启动。
* ``gui/src/process.rs`` 以程序目录为工作目录，启动同目录的 ``pTermini.exe``。
  它用 Windows 作业对象管理子进程，从标准错误读取日志和 ``PTERMINI_FASTA=`` 标记。
  只有进程正常退出、标记有效且文件存在时，界面才显示 **Completed**。

从原始库到候选区间
------------------------

以下路径相对于 ``cli/src``。

1. **准备输入。** ``main.rs`` 将 ``run`` 交给 ``workflow.rs``。后者解析参数、
   预留输出位置并创建 ``INCOMPLETE``。``input.rs`` 解析 FASTA；``uniprot.rs``
   按编号和完整序列核对注释。按需联网时，``workflow/fetch.rs`` 组织查询，
   ``workflow/fetch/pool.rs`` 和 ``transfer.rs`` 分别处理并发调度和 HTTP 响应。
   任务目录保存 ``original.target.fasta`` 和 ``snapshot.json``。
2. **确定报告。** ``workflow.rs`` 在跳过、导入和新搜索之间分流。只有新搜索才调用
   ``pfind_search.rs`` 复制谱图、按需运行 pParse 并调用 pFind。
   ``pfind_search/config.rs`` 处理模板，``pfind_search/linker.rs`` 解析交联剂并生成修饰。
3. **归一化证据。** ``uniprot.rs`` 将位置明确的加工注释转换为候选区间。
   有报告时，``pfind_import.rs`` 在原始库上重定位肽段；``enzyme.rs`` 判断酶切边界，
   ``pfind_import/terminal.rs`` 按方向和端点筛选支持证据。两路分别在任务的
   ``uniprot`` 和 ``pfind`` 子目录写出 ``normalized.boundaries.tsv`` 和 ``import_audit.tsv``。

例如，父蛋白长 300 个残基，按从 1 开始、包含两端的坐标计数。合格的非酶切 N 端位于
第 45 位时，候选为 45–300。非酶切 C 端位于第 111 位时，候选为 1–111，
同时推断下游的 112–300。后者不是直接鉴定到的下游肽段；两个独立切口不会拼成 45–111。

从证据到输出
----------------

``workflow.rs`` 把选定的证据文件写入 ``build.json``。``model.rs`` 定义配置、证据和父坐标映射；
``lib.rs`` 的 ``prepare`` 校验区间、合并相同候选序列并保留来源映射。
``output.rs`` 的 ``write_build`` 写入 ``database`` 下的 FASTA 和各张 TSV 表。

``workflow.rs`` 写出任务级 ``manifest.json``，完成结果文件并清除 ``INCOMPLETE``，
再向标准错误写出结果标记。``main.rs`` 将摘要以 JSON 写到标准输出。
要追溯某个端点，先从 :ref:`结果表 <run-results-zh>` 找到 ``evidence_id``，
再查对应的 ``import_audit.tsv``。

``run`` 在 ``workflow.rs`` 中区分 :ref:`外部过滤报告、普通报告和新搜索 <pfind-zh>`，
并将所用的 q 值策略记入 ``pfind_q_value_policy``。分步命令 ``import-pfind --config``
则按配置中的 ``max_engine_q_value`` 执行。

.. _docs-build-zh:

本地构建文档
----------------

只需 Python 3.12，无需先编译 Rust 程序。
在仓库根目录运行以下 PowerShell 命令，将虚拟环境和 HTML 放在源码目录之外：

.. code-block:: powershell

   $preview = Join-Path $env:TEMP 'pTermini-docs'
   python -m venv "$preview\venv"
   $python = "$preview\venv\Scripts\python.exe"
   & $python -m pip install -r docs/requirements.txt
   & $python -m sphinx -W -n -E -a -b html -d "$preview\doctrees" docs "$preview\html"

打开 ``$preview\html\index.html`` 查看文档。``-W`` 将警告视为构建失败。
Read the Docs 通过根目录的 ``.readthedocs.yaml`` 安装相同依赖，加载 ``docs/conf.py``，
以 ``docs/index.rst`` 为入口构建 HTML。

上一页：:ref:`可选的 pFind 证据 <pfind-zh>` · :ref:`首页 <index-zh>`
