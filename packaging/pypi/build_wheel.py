"""不用 setuptools/wheel，直接手搓平台 wheel。

用法：
    python build_wheel.py --exe psqc.exe --bin-name psqc.exe --platform win_amd64
    python build_wheel.py --exe psqc --bin-name psqc --platform manylinux_2_17_x86_64
    python build_wheel.py --exe psqc --bin-name psqc --platform macosx_11_0_arm64

产物：dist/psqc-<version>-py3-none-<platform>.whl
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
NAME = "psqc"
VERSION = "2.9.0"
DIST_INFO = f"{NAME}-{VERSION}.dist-info"

TEMPLATE_COUNT = 154

METADATA = f"""Metadata-Version: 2.1
Name: {NAME}
Version: {VERSION}
Summary: 一条命令铺好规范工程目录：{TEMPLATE_COUNT} 个内置模板
Home-page: https://github.com/yxpil/psqc
Author: yxpil
Author-email: hi@yxpil.com
License: MIT
Keywords: scaffold,project-generator,boilerplate,cli,templates
Requires-Python: >=3.8
Classifier: Environment :: Console
Classifier: License :: OSI Approved :: MIT License
Classifier: Programming Language :: Python :: 3
Classifier: Topic :: Software Development :: Code Generators
Description-Content-Type: text/markdown

psqc — Project Structure Quick Creator

一条命令把规范工程目录铺好：{TEMPLATE_COUNT} 个内置模板，单文件零依赖。

    psqc javaweb my-app
    psqc ui
    psqc search vtreact

文档：https://github.com/yxpil/psqc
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
    parser.add_argument("--bin-name", default="psqc.exe", help="wheel 内文件名，如 psqc.exe / psqc")
    parser.add_argument("--platform", default="win_amd64", help="wheel 平台标签")
    parser.add_argument("--out", default=str(HERE / "dist"))
    args = parser.parse_args()

    exe = Path(args.exe)
    if not exe.exists():
        raise SystemExit(f"找不到二进制：{exe}（先 cargo build --release 并复制到 dist/）")

    wheel = f"""Wheel-Version: 1.0
Generator: psqc-build-wheel 1.1
Root-Is-Purelib: false
Tag: py3-none-{args.platform}
"""

    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    wheel_path = out_dir / f"{NAME}-{VERSION}-py3-none-{args.platform}.whl"

    payload: dict[str, bytes] = {
        "psqc/__init__.py": (HERE / "psqc" / "__init__.py").read_bytes(),
        "psqc/__main__.py": (HERE / "psqc" / "__main__.py").read_bytes(),
        f"psqc/data/{args.bin_name}": exe.read_bytes(),
        f"{DIST_INFO}/METADATA": METADATA.encode(),
        f"{DIST_INFO}/WHEEL": wheel.encode(),
        f"{DIST_INFO}/entry_points.txt": ENTRY_POINTS.encode(),
    }

    # 模板和默认配置放在 psqc/data/，与 data/psqc(.exe) 同级，用户可直接编辑。
    templates = ROOT / "templates"
    if not templates.is_dir():
        raise SystemExit(f"找不到模板目录：{templates}")
    for path in sorted(templates.rglob("*")):
        if path.is_file():
            rel = path.relative_to(templates).as_posix()
            payload[f"psqc/data/templates/{rel}"] = path.read_bytes()
    for name in ("psqc.toml", "dependencies.toml", "errors.toml"):
        src = ROOT / name
        if src.is_file():
            payload[f"psqc/data/{name}"] = src.read_bytes()

    records: list[str] = []
    with zipfile.ZipFile(wheel_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for name, data in payload.items():
            info = zipfile.ZipInfo(name, date_time=(2026, 12, 20, 0, 0, 0))
            info.external_attr = 0o644 << 16
            if name == f"psqc/data/{args.bin_name}":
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
