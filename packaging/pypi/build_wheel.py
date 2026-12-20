"""不用 setuptools/wheel，直接手搓一个平台 wheel。

用法：python build_wheel.py [--exe ..\\..\\dist\\psqc.exe] [--out dist]

产物：dist/psqc-2.3.0-py3-none-win_amd64.whl
只支持 Windows x64 —— 这正是当前 Release 提供的唯一二进制；其他平台请用
GitHub Release 或 cargo install，后续可由 CI 产出更多平台的 wheel。
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
NAME = "psqc"
VERSION = "2.3.0"
DIST_INFO = f"{NAME}-{VERSION}.dist-info"
PLATFORM_TAG = "win_amd64"
WHL_NAME = f"{NAME}-{VERSION}-py3-none-{PLATFORM_TAG}.whl"

METADATA = f"""Metadata-Version: 2.1
Name: {NAME}
Version: {VERSION}
Summary: 一条命令铺好规范工程目录：93 个内置模板
Home-page: https://github.com/yxpil/psqc
Author: yxpil
Author-email: hi@yxpil.com
License: MIT
Keywords: scaffold,project-generator,boilerplate,cli,templates
Requires-Python: >=3.8
Classifier: Environment :: Console
Classifier: License :: OSI Approved :: MIT License
Classifier: Operating System :: Microsoft :: Windows
Classifier: Programming Language :: Python :: 3
Classifier: Topic :: Software Development :: Code Generators
Description-Content-Type: text/markdown

psqc — Project Structure Quick Creator

一条命令把规范工程目录铺好：93 个内置模板，单文件零依赖。

    psqc javaweb my-app
    psqc ui
    psqc search vtreact

文档：https://github.com/yxpil/psqc
"""

WHEEL = f"""Wheel-Version: 1.0
Generator: psqc-build-wheel 1.0
Root-Is-Purelib: false
Tag: py3-none-{PLATFORM_TAG}
"""

ENTRY_POINTS = """[console_scripts]
psqc = psqc.__main__:main
"""


def record_hash(data: bytes) -> str:
    digest = hashlib.sha256(data).digest()
    return "sha256=" + base64.urlsafe_b64encode(digest).rstrip(b"=").decode()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--exe", default=str(HERE.parent.parent / "dist" / "psqc.exe"))
    parser.add_argument("--out", default=str(HERE / "dist"))
    args = parser.parse_args()

    exe = Path(args.exe)
    if not exe.exists():
        raise SystemExit(f"找不到二进制：{exe}（先 cargo build --release 并复制到 dist\\）")

    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    wheel_path = out_dir / WHL_NAME

    # 包内文件：源码 + data/psqc.exe
    payload: dict[str, bytes] = {
        "psqc/__init__.py": (HERE / "psqc" / "__init__.py").read_bytes(),
        "psqc/__main__.py": (HERE / "psqc" / "__main__.py").read_bytes(),
        "psqc/data/psqc.exe": exe.read_bytes(),
        f"{DIST_INFO}/METADATA": METADATA.encode(),
        f"{DIST_INFO}/WHEEL": WHEEL.encode(),
        f"{DIST_INFO}/entry_points.txt": ENTRY_POINTS.encode(),
    }

    records: list[str] = []
    with zipfile.ZipFile(wheel_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for name, data in payload.items():
            info = zipfile.ZipInfo(name, date_time=(2026, 12, 20, 0, 0, 0))
            info.external_attr = 0o644 << 16
            if name.endswith(".exe"):
                info.external_attr = 0o755 << 16
            zf.writestr(info, data)
            records.append(f"{name},{record_hash(data)},{len(data)}")

        record_name = f"{DIST_INFO}/RECORD"
        records.append(f"{record_name},,")
        zf.writestr(record_name, "\n".join(records) + "\n")

    size = wheel_path.stat().st_size
    print(f"已生成 {wheel_path}  ({size / 1024 / 1024:.2f} MB)")


if __name__ == "__main__":
    main()
