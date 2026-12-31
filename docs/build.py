import argparse
from pathlib import Path
import subprocess
import sys


def build(output):
    docs = Path(__file__).resolve().parent
    cache = output.parent / "doctrees"
    for source, language, target in [("en", "en", output), ("zh", "zh_CN", output / "zh")]:
        subprocess.run(
            [
                sys.executable, "-B", "-m", "sphinx",
                "-W", "-n", "-E", "-a", "-b", "html",
                "-c", docs, "-D", f"language={language}",
                "-d", cache / source, docs / source, target,
            ],
            check=True,
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Build the English and Chinese pTermini manuals.")
    parser.add_argument("output", type=Path, help="HTML directory (Chinese pages go in zh/)")
    build(parser.parse_args().output)
