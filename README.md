# pTermini 1.0.0

[English documentation](https://ptermini.readthedocs.io/en/stable/) · [中文文档](https://ptermini.readthedocs.io/en/stable/zh/index.html)

pTermini expands a target FASTA with candidate protein termini from UniProt annotations and optional Open-pFind results. The Windows GUI (`gui/`) launches `pTermini.exe` from the same folder. The CLI and database builder are in `cli/`.

On Windows x64, install stable Rust (MSVC with Cargo) and Visual Studio Build Tools (Desktop development with C++, including the Windows SDK). In PowerShell, run from the repository root:

```powershell
cargo build --release --locked --manifest-path gui/Cargo.toml --target-dir target
cargo build --release --locked --manifest-path cli/Cargo.toml --target-dir target
.\target\release\pTermini.exe --help
```

Keep `pTermini-GUI.exe`, `pTermini.exe` and `pFind.cfg` together in `target/release` or copy all three to another folder. For UniProt alone, select **Skip pFind** in the GUI. This is the CLI default.

[MIT License](LICENSE)

## 中文

pTermini 根据 UniProt 注释和可选的 Open-pFind 结果，为原始目标 FASTA 补充候选蛋白质末端。Windows 图形界面（`gui/`）调用同目录的命令行程序建库，建库核心和命令行程序均在 `cli/` 中。

在 Windows x64 上安装 Rust 稳定版（MSVC，含 Cargo）和 Visual Studio Build Tools（使用 C++ 的桌面开发，含 Windows SDK）。在仓库根目录打开 PowerShell，运行：

```powershell
cargo build --release --locked --manifest-path gui/Cargo.toml --target-dir target
cargo build --release --locked --manifest-path cli/Cargo.toml --target-dir target
.\target\release\pTermini.exe --help
```

构建后，`target/release` 中会生成 `pTermini-GUI.exe`、`pTermini.exe` 和 `pFind.cfg`。移至其他目录时，请一起复制这三个文件。只用 UniProt 时，在图形界面选择 **Skip pFind**；命令行默认即为此模式。

[MIT 许可证](LICENSE)
