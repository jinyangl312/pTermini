命令行（CLI）
================

第一次运行
--------------

先把 ``human.fasta`` 和 ``human.json`` 放在一起，详见 :doc:`准备程序和输入文件 <setup>`。
在 ``pTermini.exe`` 所在目录打开 PowerShell，替换示例路径后运行：

.. code-block:: powershell

   .\pTermini.exe run --fasta "D:\data\human.fasta"

这条命令自动读取 ``D:\data\human.json``，使用全部四类 UniProt 注释，
不联网、不调用 pFind。与图形界面不同，命令行默认不需要已有的 pFind 报告。
若只需信号肽和成熟链，可追加 ``--types 'signal,chain'``。
可选值是 ``signal``、``transit``、``propeptide`` 和 ``chain``。

如果 JSON 不在默认位置，或尚未下载，改用以下一种方式：

* 指定本地 JSON，优先于同名文件：

  .. code-block:: powershell

     .\pTermini.exe run --fasta D:\data\human.fasta --uniprot D:\annotations\entries.json

* 仅在缺少同名 JSON 时允许联网获取：

  .. code-block:: powershell

     .\pTermini.exe run --fasta D:\data\human.fasta --fetch-uniprot

.. _run-results:

确认结果和来源
--------------------

命令结束后，先检查 ``$LASTEXITCODE`` 是否为 ``0``。成功时，标准输出的 JSON 摘要中
``expanded_fasta`` 给出结果路径；标准错误中的 ``PTERMINI_FASTA=`` 行指向同一文件。

默认在输入 FASTA 旁生成以下文件和目录。遇到重名时，两者一起编号，
例如 ``human.2.expanded.target.fasta`` 和 ``human.2.pTermini``。请以本次返回的路径为准。

.. code-block:: text

   D:\data\human.expanded.target.fasta
   D:\data\human.pTermini\
       run.json
       run.log
       manifest.json
       database\entries.tsv
       database\evidence.tsv

* ``run.json`` 记录参数，``run.log`` 记录过程和警告，``manifest.json`` 汇总结果。
* 在 ``database\entries.tsv`` 中按 ``entry_id`` 查父蛋白及起止坐标，
  再到 ``database\evidence.tsv`` 查同一条目的证据来源。
* 如需自定任务目录，追加 ``--out D:\runs\task01``。目录须不存在或为空；
  此时结果位于 ``D:\runs\task01\database\expanded.target.fasta``，不另存到原库旁。

.. admonition:: 警告
   :class: warning

   停止或失败后可能留下部分文件。如果任务目录中有 ``INCOMPLETE``，
   即使看到 ``manifest.json`` 也不要使用该结果。

需要加入鉴定证据时，请看 :doc:`可选的 pFind 证据 <pfind>`。
完整参数可用 ``.\pTermini.exe --help`` 查看。
