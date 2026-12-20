## 新增

- **跨平台包管理器**（`src/pkg.rs`）：Windows 用 winget / choco / scoop，macOS 用 brew，Linux 用 yay / paru / pacman / apt / dnf / zypper / apk，另有 pip / cargo / npm；覆盖 60+ 工具（含 Fortran / COBOL / Ada / Crystal / Odin / V / Scala / Racket 等偏门语言）
- `psqc pkg <工具> [--dry-run]`、`psqc doctor --fix`、生成后自动执行，三处共用同一层；没有配方时按 Windows / macOS / Debian / Fedora / Arch 分行给出安装命令
- `psqc version` / `psqc update [--force] [--download]`：检查 GitHub Releases、24 小时缓存、按平台下载
- **TUI**：`←` `→` 切换「模板 / 收藏 / 最近」三个模式，`↑` `↓` 选择，`Enter` 确认，`Ctrl+S` 收藏，底部常驻版本号与「↑ vX 可用」提示；配色统一成青色
- `psqc case` / `psqc save` 作为 `pack` 的别名：把任意文件夹沉淀成结构案例，之后 `psqc <id> 名字` 直接克隆
- GitHub Actions：`ci.yml`（三平台 clippy + 单测 + 冒烟）、`release.yml`（4 个目标构建打包并自动挂 Release）
- `scripts/install.sh`：macOS / Linux 一键安装

## 下载

| 平台 | 文件 |
| --- | --- |
| Windows x64 | `psqc-x86_64-pc-windows-msvc.zip`（或直接用 `psqc.exe`） |
| macOS Apple Silicon | `psqc-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `psqc-x86_64-apple-darwin.tar.gz` |
| Linux x64（静态，不挑 glibc） | `psqc-x86_64-unknown-linux-musl.tar.gz` |

Linux / macOS 一条命令：

```bash
curl -fsSL https://raw.githubusercontent.com/yxpil/psqc/main/scripts/install.sh | bash
```

## 校验

- `psqc.exe` SHA256：`bd5fc385d877aabe2383ddeeb931589602b504cb5ae63fcf2104d824a52f468e`
- Linux 产物已在 Debian/Ubuntu 实测：`static-pie`、无 GLIBC 依赖、`psqc list | head` 不 panic
- 本版修复：Linux / macOS 拒绝 `C:/x` 盘符路径；Unix 恢复 SIGPIPE；Linux 改为 musl 静态链接；管道下游关闭时静默退出（Windows 不再刷 panic）
