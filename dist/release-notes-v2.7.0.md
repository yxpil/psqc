# psqc v2.7.0 — 依赖目录与获取方式

所有模板的依赖不再只写一个名字：新增仓库根目录 `dependencies.toml`，集中记录 **126 个工具**的用途、版本建议、官网和各平台安装方式。

## 新增

- `dependencies.toml`：依赖目录，编译进 exe，作为唯一事实来源。
  - 字段：`name` / `version` / `purpose` / `url` / `manual`
  - 包名：`winget` / `choco` / `scoop` / `brew` / `apt` / `dnf` / `pacman` / `apk`
  - 生态：`pip` / `cargo` / `npm`
- `psqc deps [模板]`（别名 `dep` / `dependencies`）
  - 默认列出所有模板实际用到的依赖
  - `--all` 连未被引用的目录条目一起看
  - `--missing` 只看本机缺的
  - `--write` 在当前目录生成 `DEPENDENCIES.md`
  - `--json` 机器可读
- `psqc info`：新增「依赖与获取方式」区块，逐个显示版本、用途、安装命令、官网。
- `psqc doctor`：缺失工具现在附带获取命令与官网。
- `psqc pkg` / `doctor --fix`：改为优先读取 `dependencies.toml` 的包名，新增工具不用改 Rust 代码。
- 补齐 `arduino-sketch`、`godot-game`、`love2d-game`、`wechat-miniprogram` 的依赖声明。

## 覆盖

运行时（Node / Python / Java / Go / Rust / .NET / PHP / Ruby…）、构建工具（Maven / Gradle / CMake / Meson / Make…）、交叉工具链（ARM / AVR / MIPS / SDCC / cc65 / RGBDS）、模拟器（QEMU / DOSBox / VICE / Fuse）、冷门语言（Ada / COBOL / Crystal / V / Odin / Zig / Nim…）以及 MASM/TASM 等老汇编工具。

## 验证

- `cargo test --release`：43 项通过
- 新增测试：模板引用的每个工具都必须在 `dependencies.toml` 中登记
- `clippy -D warnings` 通过
- `psqc deps --all` 返回 126 项，模板依赖零缺失
