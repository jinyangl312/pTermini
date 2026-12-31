准备程序和输入文件
==================

使用 Windows x64 安装包时，无需从源码构建。安装后直接打开 ``pTermini-GUI.exe``。
请将 ``pTermini-GUI.exe``、``pTermini.exe`` 和 ``pFind.cfg`` 保留在同一安装目录。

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

默认不联网。缺少同名 JSON 时，可以在 :doc:`图形界面 <gui>` 的提示框中选择另一份本地 JSON，
或在 :doc:`命令行 <cli>` 中指定它。只有显式允许获取时，程序才通过系统的
``curl.exe`` 向 UniProt 查询公共蛋白编号，不发送 FASTA 标题、序列、文件或谱图。
所有批次成功并通过校验后，程序会在 FASTA 旁保存同名 JSON，供下次离线使用。
