pTermini 文档
======================

pTermini 根据 UniProt 加工注释和可选的 Open-pFind 鉴定结果，
为原始蛋白库补充 N 端、C 端和成熟链候选序列。输出的 FASTA 保留原始序列，
相同的新增序列只写一次。程序不生成 decoy，也不估计错误发现率。

.. container:: routes

   .. container:: user-route

      **用户指南**

      :doc:`准备程序和输入文件 <setup>`

      :doc:`图形界面（GUI） <gui>`

      :doc:`命令行（CLI） <cli>`

      :doc:`可选的 pFind 证据 <pfind>`

   .. container:: dev-route

      **开发者指南**

      :doc:`核心代码与数据流 <developer>`

      :ref:`本地构建文档 <docs-build>`

      从 Windows 界面到命令行，再到结果文件，了解一次建库的完整流程。

.. tip::

   **只用 UniProt？** 图形界面默认需要已有报告，请改选 **Skip pFind**。界面调用同目录的命令行程序建库。在 PowerShell 中直接运行命令行时，默认只用 UniProt。两种方式都无需安装 pFind。

.. toctree::
   :caption: 用户指南
   :hidden:

   setup
   gui
   cli
   pfind

.. toctree::
   :caption: 开发者指南
   :hidden:

   developer
