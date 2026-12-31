核心代码与数据流
================

``gui`` 和 ``cli`` 是独立的 Rust 工程，构建命令见 :doc:`准备工作 <setup>`。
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
要追溯某个端点，先从 :ref:`结果表 <run-results>` 找到 ``evidence_id``，
再查对应的 ``import_audit.tsv``。

``run`` 在 ``workflow.rs`` 中区分 :doc:`外部过滤报告、普通报告和新搜索 <pfind>`，
并将所用的 q 值策略记入 ``pfind_q_value_policy``。分步命令 ``import-pfind --config``
则按配置中的 ``max_engine_q_value`` 执行。

.. _docs-build:

本地构建文档
----------------

只需 Python 3.12，无需先编译 Rust 程序。
在仓库根目录运行以下 PowerShell 命令，将虚拟环境和 HTML 放在源码目录之外：

.. code-block:: powershell

   $preview = Join-Path $env:TEMP 'pTermini-docs'
   python -m venv "$preview\venv"
   $python = "$preview\venv\Scripts\python.exe"
   & $python -m pip install -r docs/requirements.txt
   & $python docs/build.py "$preview\html"

打开 ``$preview\html\zh\index.html`` 查看中文文档，或打开 ``$preview\html\index.html``
查看英文文档。点击右上角的语言按钮即可切换到另一种语言的对应页面。
分享离线文档时，请复制整个 ``html`` 目录，无需复制旁边的 ``doctrees`` 缓存。

``docs/build.py`` 使用 Sphinx 的 ``-W -n -E -a`` 参数分别构建 ``docs/en`` 和 ``docs/zh``。
两种语言共用 ``docs/conf.py``、模板和图片，各自生成搜索索引。出现警告时构建失败。
根目录的 ``.readthedocs.yaml`` 调用同一脚本，将整个站点构建到 ``$READTHEDOCS_OUTPUT/html``。
