#!/usr/bin/env bash
# psqc 一键安装脚本（macOS / Linux）
#
#   curl -fsSL https://raw.githubusercontent.com/yxpil/psqc/main/scripts/install.sh | bash
#
# 可选环境变量：
#   PSQC_VERSION=v2.3.0   指定版本（默认 latest）
#   PSQC_PREFIX=~/.local  安装前缀（默认 ~/.local，装到 $PSQC_PREFIX/bin）
set -euo pipefail

REPO="yxpil/psqc"
VERSION="${PSQC_VERSION:-latest}"
PREFIX="${PSQC_PREFIX:-$HOME/.local}"

os="$(uname -s)"
arch="$(uname -m)"

case "$os" in
  Linux)
    case "$arch" in
      x86_64|amd64) target="x86_64-unknown-linux-musl" ;;
      aarch64|arm64) target="aarch64-unknown-linux-musl" ;;
      *) echo "不支持的架构：$arch" >&2; exit 1 ;;
    esac
    ;;
  Darwin)
    case "$arch" in
      x86_64) target="x86_64-apple-darwin" ;;
      arm64) target="aarch64-apple-darwin" ;;
      *) echo "不支持的架构：$arch" >&2; exit 1 ;;
    esac
    ;;
  *)
    echo "这个脚本只用于 macOS / Linux；Windows 请下载 psqc-x86_64-pc-windows-msvc.zip 或用 winget/scoop" >&2
    exit 1
    ;;
esac

if [ "$VERSION" = "latest" ]; then
  url="https://github.com/$REPO/releases/latest/download/psqc-$target.tar.gz"
else
  url="https://github.com/$REPO/releases/download/$VERSION/psqc-$target.tar.gz"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "→ 下载 $url"
if command -v curl >/dev/null 2>&1; then
  curl -fL --retry 2 -o "$tmp/psqc.tar.gz" "$url"
else
  wget -O "$tmp/psqc.tar.gz" "$url"
fi

tar xzf "$tmp/psqc.tar.gz" -C "$tmp"
mkdir -p "$PREFIX/bin"
install -m 755 "$tmp/psqc" "$PREFIX/bin/psqc"

# 模板和配置放在 exe 同目录，用户可以直接改 TOML。
rm -rf "$PREFIX/bin/templates"
cp -R "$tmp/templates" "$PREFIX/bin/templates"
for f in psqc.toml dependencies.toml errors.toml; do
  if [ -f "$tmp/$f" ]; then
    install -m 644 "$tmp/$f" "$PREFIX/bin/$f"
  fi
done

echo "✓ 已安装：$PREFIX/bin/psqc"
case ":$PATH:" in
  *":$PREFIX/bin:"*) ;;
  *) echo "提示：把 $PREFIX/bin 加进 PATH，例如 export PATH=\"$PREFIX/bin:\$PATH\"" ;;
esac
"$PREFIX/bin/psqc" --version
