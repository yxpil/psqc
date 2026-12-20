"""psqc：把参数透传给随 wheel 打包的原生二进制。"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

__version__ = "2.2.0"

_EXE_NAME = "psqc.exe" if os.name == "nt" else "psqc"


def binary_path() -> Path:
    """返回随包分发的 psqc 可执行文件路径。"""
    return Path(__file__).resolve().parent / "data" / _EXE_NAME


def main() -> None:
    exe = binary_path()
    if not exe.exists():
        sys.stderr.write(
            "psqc 二进制缺失（wheel 可能未包含当前平台的构建）。\n"
            "请从 https://github.com/yxpil/psqc/releases 下载，或 cargo install --git https://github.com/yxpil/psqc\n"
        )
        raise SystemExit(127)

    try:
        completed = subprocess.run([str(exe), *sys.argv[1:]], check=False)
    except OSError as exc:
        sys.stderr.write(f"启动 psqc 失败：{exc}\n")
        raise SystemExit(127) from exc

    raise SystemExit(completed.returncode)


if __name__ == "__main__":
    main()
