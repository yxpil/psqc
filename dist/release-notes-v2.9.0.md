## psqc v2.9.0

**模板不再编译进 exe，改为放在 exe 同目录。** 以后加模板、改模板直接编辑 TOML，不用重新编译。

### 变化

- 发行包结构：`psqc.exe` + `templates/` + `psqc.toml` + `dependencies.toml` + `errors.toml` 同一层。
- 模板加载顺序：`PSQC_TEMPLATES_DIR` → exe 同级 `templates/` → `%APPDATA%\psqc\templates\` → 当前目录 `templates/`；后者覆盖前者同 id 模板。
- `psqc.toml` 放在 exe 同级即可改默认作者、groupId、版本号、语言等设置。
- `dependencies.toml` 也支持 exe 同级覆盖，改工具版本、安装命令、官网立即生效。
- npm 包和 PyPI wheel 都带模板与默认配置；安装后可直接编辑 `vendor/templates/` 或 `psqc/data/templates/`。
- `scripts/install.ps1` / `install.sh` 安装时会一起复制模板和配置。
- `psqc list` 仍显示「内置 N · 自定义 M」；`psqc export` 改为导出合并后的全部模板。

### 验证

- 单独把 `psqc.exe` 放到空目录：给出明确提示「把 templates/ 放在 exe 旁边」。
- exe + `templates/` 放到任意目录，从其他 cwd 运行：154 个模板正常加载、能生成工程。
- 修改 exe 同级 `templates/rust.toml` 立即生效；修改 `psqc.toml` 的 `version = "9.9.9"`，`psqc info rust-cli` 显示 9.9.9。
- 修改 exe 同级 `dependencies.toml`，`psqc deps node` 显示新名称。
- 44 项单元测试通过，`cargo clippy --all-targets -- -D warnings` 通过。
- Windows zip / tar.gz 解压后均为 `psqc` + `templates/` + 三个 TOML。

### 安装

Windows 用户可以直接下载安装包，二选一：

- `psqc-x86_64-pc-windows-msvc-setup.exe`：NSIS 安装包，体积更小。
- `psqc-x86_64-pc-windows-msvc-inno-setup.exe`：Inno Setup 安装包，带标准卸载程序。

两个安装包都按当前用户安装到 `%LOCALAPPDATA%\Programs\psqc`，不需要管理员权限；安装时自动把该目录写入用户 `Path`，打开新终端即可运行 `psqc`。卸载时会移除 PATH 条目。安装内容同样包含 `templates/` 和三个 TOML，装完就能直接改模板。

也可以下载对应平台压缩包，**解压整个目录**后把目录加入 PATH；不要只复制 exe。
