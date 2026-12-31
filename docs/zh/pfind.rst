可选的 pFind 证据
========================

选择一种模式
-------------------

三种模式都使用 UniProt 注释。在 :doc:`图形界面 <gui>` 中先选 **pFind Annotation** 模式，
再填写该模式的选项，最后点 **Start**。以下 :doc:`命令行 <cli>` 示例假定已在 FASTA 旁准备
同名 JSON，并在程序目录打开 PowerShell。

Skip pFind：只用 UniProt
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

在 GUI 中需要手动选择 **Skip pFind**。这是 CLI 的默认行为，使用 ``run`` 时不传 pFind
或筛选参数即可。无需报告、谱图或 pFind 安装目录。

Existing results：导入已有报告
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

这是 GUI 的默认模式。在 **pFind result** 旁点 **Folder** 选择任务目录或 ``result`` 目录，
也可点 **.spectra** 直接选文件。使用原搜索的目标 FASTA，不启动搜索，无需安装 pFind。

.. code-block:: powershell

   .\pTermini.exe run --fasta D:\data\human.fasta --pfind-result D:\task\result

程序在所选目录及其 ``result`` 子目录中优先找 ``pFind-Filtered.spectra``，
其次找 ``pFind.spectra``。有歧义时请直接指定文件。

**已有报告的文件名影响筛选。** 对直接指定或从目录选出的 ``pFind-Filtered.spectra``
（不区分大小写），``run`` 沿用上游过滤，不再要求 q ≤ 0.01。导入 ``pFind.spectra`` 或其他普通
``.spectra`` 文件时仍要求 q ≤ 0.01。不要将原始报告改名为过滤报告。

New search：启动新搜索
~~~~~~~~~~~~~~~~~~~~~~~~~~~~

需要完整安装 pFind 3。在 **pFind bin folder** 选择安装目录下的 ``bin``，
用 **Add files** 添加 PF2 或 RAW 文件。CLI 中每个文件使用一个 ``--spectra``。
``--pfind-bin`` 和 ``--pfind-result`` 不能同时指定。

.. code-block:: powershell

   .\pTermini.exe run --fasta D:\data\human.fasta `
       --pfind-bin D:\pFind3\bin --spectra D:\data\sample_HCDFT.pf2

* 路径请用不含 ``%`` 的简短英文名，谱图文件不要重名。程序会复制谱图；
  RAW 还需用 pParse 转换，请预留空间并保留 ``bin\template\param\pParse.cfg``。
* 新搜索使用原始目标库。要调整参数，运行前修改 ``pTermini.exe`` 旁的 ``pFind.cfg``，
  保留 ``Trypsin KR _ C`` 酶切规则。模板缺失时使用内置默认值。
  任务目录的 ``search\param\pFind.cfg`` 记录实际参数，
  报告在 ``search\result``，引擎日志在 ``search\runtime``。
* 新搜索总是要求 q ≤ 0.01，即使本次生成的文件名为 ``pFind-Filtered.spectra``。

单独执行分步命令 ``import-pfind --config`` 时，按配置中的 ``max_engine_q_value`` 筛选，
不套用 ``run`` 的文件名规则。

如何筛选新端点
--------------------

``run`` 的两种 pFind 模式都只接受序列合法、q 值有限且在 [0, 1] 内、``Final_Score`` 有限的
``target`` 记录。程序在原库重定位肽段，按 ``Trypsin KR _ C`` 只取恰好一端不符合酶切规则的肽段。
请核对已有报告的酶切规则。

在 **Filter for new terminal** 下，勾选的条件满足任意一项即可。
默认勾选前两项，对应 CLI 的 ``--filter default``，即 ``scans,near60``。

* **Spectra ≥ 2** （``scans``）：同一父蛋白、同一方向的同一端点至少有两个不同的
  ``(raw, scan)`` 组合。
* **Start position ≤ 60 aa** （``near60``）：直接观测到的 N 端位于前 60 位，含第 60 位，不适用于 C 端。
* **With mono/loop** （``mono-loop``）：至少一条合格记录带有所选交联剂的 mono 或 loop
  修饰，修饰不必在端点。
* **No filter** （``--filter all``）：保留所有合格半酶切端点，不取消质量和酶切要求。
  ``all`` 不能与其他条件组合。

交联剂选项
------------

使用交联剂时，在 **Load xlink.ini from (optional)** 指定对应文件，再在 **Linker:** 选择名称。
在 GUI 中，新搜索留空路径时从 ``bin`` 读取 ``xlink.ini``。首次选定交联剂会勾选 **With mono/loop**；
CLI 需显式加入 ``mono-loop`` 并同时指定 ``--xlink-ini`` 和 ``--linker``，例如：

.. code-block:: powershell

   .\pTermini.exe run --fasta D:\data\human.fasta --pfind-result D:\task\result `
       --filter 'scans,near60,mono-loop' --xlink-ini D:\pFind3\bin\xlink.ini --linker BS3

导入已有报告不会补加修饰。新搜索中，**With mono/loop** 会同时启用
**Add mono/loop modifications**。若只想添加搜索修饰，取消前者并勾选后者；
对应 CLI 在新搜索命令上添加交联剂参数对，保留默认筛选。
