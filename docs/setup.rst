Setup / 准备程序和输入文件
================================

English
+++++++

:ref:`跳至中文 <setup-zh>`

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

Previous: :doc:`Home <index>` · Next: :doc:`Graphical interface <gui>`

.. rst-class:: language-zh-CN

.. _setup-zh:

中文
+++++

:doc:`Back to English <setup>`

从源码构建
----------------

在 Windows x64 上安装 Rust 稳定版（MSVC 工具链，含 Cargo），以及
Visual Studio Build Tools 的“使用 C++ 的桌面开发”工作负载和 Windows SDK。
在包含 ``gui`` 和 ``cli`` 的仓库根目录打开 PowerShell，运行：

.. code-block:: powershell

   cargo build --release --locked --manifest-path gui/Cargo.toml --target-dir target
   cargo build --release --locked --manifest-path cli/Cargo.toml --target-dir target
   .\target\release\pTermini.exe --help

两次构建共用 ``target\release``。直接在其中运行，或将以下三件一起复制到同一目录：

* ``pTermini-GUI.exe``：图形界面，只调用同目录的 ``pTermini.exe``。
* ``pTermini.exe``：命令行建库程序，也可在 PowerShell 中直接运行。
* ``pFind.cfg``：新搜索的参数模板。CLI 构建时从 ``cli\pFind.cfg`` 生成，不覆盖已有文件。

准备离线注释
----------------

从同一批 UniProtKB 查询结果下载 FASTA 和完整 JSON，解压后放入可写目录。
保留 UniProt 原始标题，用相同的主文件名，例如：

.. code-block:: text

   D:\data\human.fasta
   D:\data\human.json

FASTA 提供蛋白序列，JSON 提供加工位置。请使用仅含目标蛋白的原始库，
不要使用含 decoy 的库或已经扩展过的库。若导入已有鉴定结果，请用当时搜索的原始目标库。

JSON 可以是单条 UniProtKB 记录，也可以是带 ``results`` 数组的导出文件。
程序按编号和完整序列匹配。部分匹配时，未匹配的原始序列仍保留，但不使用其 UniProt 注释；
若没有任何完整匹配，任务会停止，请核对数据库版本。更换版本时请同时更换两个文件，避免误用旧注释。

没有本地 JSON 时
----------------------

默认不联网。缺少同名 JSON 时，可以在 :ref:`图形界面 <gui-zh>` 的提示框中选择另一份本地 JSON，
或在 :ref:`命令行 <cli-zh>` 中指定它。只有显式允许获取时，程序才通过系统的
``curl.exe`` 向 UniProt 查询公共蛋白编号，不发送 FASTA 标题、序列、文件或谱图。
所有批次成功并通过校验后，程序会在 FASTA 旁保存同名 JSON，供下次离线使用。

上一页：:ref:`首页 <index-zh>` · 下一页：:ref:`图形界面 <gui-zh>`
