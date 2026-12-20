# psqc — Project Structure Quick Creator

> 一条命令，把「规范工程目录」直接铺好。**154 个外置模板**（Java / Spring Boot / Quarkus / JavaFX、React / Vue / Next / Nuxt / Remix / SvelteKit / Angular、Node / Nest / Fastify / Hono / Bun / Socket.IO / BullMQ、FastAPI / Flask / Django / Scrapy / PyTorch / Streamlit / Gradio、Rust / Axum / Actix / Tauri / Bevy / Embassy、Go / Gin / Echo / gRPC、C#、Kotlin、Flutter / React Native / 小程序、PHP / WordPress、Ruby / Swift、Godot / Pygame、**MicroPython / CircuitPython / ESP-IDF / STM32 / Pico SDK / Zephyr / AVR / 8051 / Arduino / FPGA**、CUDA、R、Clojure、Bash、PowerShell、Blender / Helm / Ansible、LaTeX / Typst、Zig / Nim、Docker / Terraform / Kustomize、Fortran / COBOL / Ada / Elixir / Erlang / Haskell / OCaml / F# / Crystal / Odin / V / Julia / Perl / Prolog / Racket / Tcl / D / Scala / Groovy / Solidity / NASM / MASM / TASM / 6502 / Z80 / 68000 / Game Boy / Vala ……），全部放在 exe 同目录的 `templates/` 里，**改 TOML 即可增删模板，不用重编译**。

还能**把任意文件夹直接当模板**、交互式 TUI 选择器、智能模糊搜索与拼写纠错、扫光/进度条/逐行浮现的终端动效、生成历史与安全撤销，以及**生成后自动装依赖 / 起服务**（--run，缺工具会告诉你装什么）。

```bash
psqc javaweb my-app              # 直接生成 Spring Boot 分层工程
psqc vite-react shop --run       # React + TS + Vite，顺手 npm install
psqc ./my-existing-project demo  # 用文件夹当模板，智能替换名称
psqc ui                          # 交互式选择器（搜索 + 预览 + 一键生成）
psqc search "我想做一个游戏"      # 中文口语也能搜
psqc new next-ap blog            # 拼错了？自动纠正到 next-app
psqc pack ./my-folder -r         # 把文件夹打包注册成可复用模板
psqc sync javaweb                # 给已有工程补齐模板里新增的文件
psqc undo                        # 撤销上一次生成（只删 psqc 创建的文件）
```

---

## 1. 安装

三个平台都有官方构建（GitHub Actions 自动产出，随 tag 发布）：

| 平台 | 下载 |
| --- | --- |
| Windows x64（安装包，NSIS） | `psqc-x86_64-pc-windows-msvc-setup.exe` |
| Windows x64（安装包，Inno Setup） | `psqc-x86_64-pc-windows-msvc-inno-setup.exe` |
| Windows x64（便携压缩包） | `psqc-x86_64-pc-windows-msvc.zip` |
| macOS Apple Silicon | `psqc-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `psqc-x86_64-apple-darwin.tar.gz` |
| Linux x64 | `psqc-x86_64-unknown-linux-musl.tar.gz` |

下载页：<https://github.com/yxpil/psqc/releases/latest>

Windows 两个安装包都是**当前用户安装**，不需要管理员权限：默认装到 `%LOCALAPPDATA%\Programs\psqc`，自动把该目录加入用户 `Path`，装完打开新终端就能直接运行 `psqc`。卸载时会移除这个 PATH 条目。两个安装包功能一致，任选其一即可；NSIS 包更小，Inno Setup 包带标准卸载程序。

> 压缩包里不只有 exe：`templates/`、`psqc.toml`、`dependencies.toml`、`errors.toml` 都在同一层。解压后保持这个目录结构，模板就能直接改；不要只把 exe 单独拎出来。安装包同样会把它们放到 exe 同目录。

macOS / Linux 一条命令装（会把模板一起装到 `~/.local/bin/templates`）：

```bash
curl -fsSL https://raw.githubusercontent.com/yxpil/psqc/main/scripts/install.sh | bash
# 安装到 ~/.local/bin/psqc；可用 PSQC_VERSION / PSQC_PREFIX 覆盖
```

从源码构建：

```powershell
cd Psqc
cargo build --release
# 产物：target/release/psqc.exe
# 在仓库根目录运行时会自动用 ./templates；装到别处要连 templates/ 一起复制
```

> 仓库放在 OneDrive 里时，建议先把构建目录挪到本地磁盘，否则会同步上百 MB 中间产物：
> `$env:CARGO_TARGET_DIR="$env:LOCALAPPDATA\psqc-build"`（`scripts/install.ps1` 已自动处理）

想在任何目录直接调用，用安装脚本（会同时复制 `templates/` 和配置文件）：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/install.ps1
```

自己打 Windows 安装包（需要 NSIS 和 Inno Setup 6）：

```powershell
winget install NSIS.NSIS
winget install JRSoftware.InnoSetup
pwsh -File scripts/build-installers.ps1
# 产物：dist/psqc-<version>-windows-x64-setup.exe（NSIS）
#       dist/psqc-<version>-windows-x64-inno-setup.exe（Inno Setup）
```

安装包按当前用户安装到 `%LOCALAPPDATA%\Programs\psqc`，不弹 UAC；安装时写用户 `Path`，卸载时移除。CI 在 Windows job 里自动构建并随 Release 上传，脚本见 `installer/psqc.nsi` 和 `installer/psqc.iss`。

Linux / macOS 源码安装：

```bash
cargo build --release
install -m755 target/release/psqc /usr/local/bin/psqc
cp -R templates /usr/local/bin/templates
```

加上命令补全（可选）：

```powershell
psqc completions powershell | Out-File -Append -Encoding utf8 $PROFILE   # 新终端生效
psqc completions bash > /etc/bash_completion.d/psqc
```

## 2. 命令总览

| 命令 | 作用 |
| --- | --- |
| `psqc`（不带参数） | 进入交互式 TUI 模板选择器（终端交互时） |
| `psqc <模板> [工程名]` | 创建工程（省略 `new` 的快捷写法） |
| `psqc new <模板\|文件夹> [工程名]` | 同上，完整写法 |
| `psqc ui`（别名 `pick` / `tui` / `explore`） | 交互式选择器：实时搜索、左右分屏预览、直接生成 |
| `psqc list [--tag x] [--language Java] [--search kw] [--json]` | 列出模板 |
| `psqc search <关键词…> [-n N] [--json]`（别名 `find`） | 智能搜索：中文同义词、子序列模糊、拼写容错、按相关度排序 |
| `psqc info <模板\|文件夹> [--json]` | 模板详情：目录树、变量、依赖、后续命令 |
| `psqc deps [模板] [--all] [--missing] [--write] [--json]`（别名 `dep`） | 依赖目录：版本、用途、官网、各平台安装命令；`--write` 生成 `DEPENDENCIES.md` |
| `psqc pack <文件夹> [-o out.toml] [--id x] [-r] [--binary]` | 把文件夹打包成模板 TOML，`-r` 注册到用户模板库 |
| `psqc run <模板> [-d 目录] [--dev] [--all]` | 在已有工程里执行该模板的「下一步」：装依赖、起服务，受阻时说明原因 |
| `pack` 的同义写法：`psqc case <文件夹> -r` / `psqc save <文件夹> -r` | 把文件夹作为「结构案例」注册进模板库，之后 `psqc <id> 名字` 直接克隆 |
| `psqc sync <模板> [-d 目录] [--overwrite] [--dry-run]` | 向已有工程补齐缺失文件（幂等，不覆盖用户改过的文件） |
| `psqc history [-n 15] [--clear] [--json]` | 查看最近生成记录 |
| `psqc undo [-y] [--dry-run]` | 撤销最近一次生成（只删 psqc 写的且仍存在的文件） |
| `psqc doctor [--json] [--fix]` | 检查本机工具链（java / node / python / cargo / flutter / dotnet / godot …），`--fix` 用本机包管理器补装 |
| `psqc pkg <工具> [--dry-run]` | 用本机包管理器安装单个工具（winget / brew / apt / pacman / pip / cargo / npm） |
| `psqc version [--json]` | 版本、目标平台、模板数量、配置目录、更新状态 |
| `psqc update [--force] [--download [DIR]] [--json]` | 检查 GitHub Releases 上的新版本，可下载当前平台压缩包 |
| `psqc config show\|path\|dir\|init` | 查看生效配置、查找路径、用户模板目录、生成配置文件 |
| `psqc export [-o psqc.toml]` | 导出「内置 + 自定义」的完整配置用于修改 |
| `psqc completions <shell>` | 生成 PowerShell / bash / zsh / fish / elvish 补全 |
| `psqc lang [code] [--temp] [--json]` | 查看 / 切换界面语言（10 种），默认写回配置文件 |

全局参数（任何子命令前都可用）：

| 参数 | 说明 |
| --- | --- |
| `-C, --config <FILE>` | 指定配置文件 |
| `--lang <CODE>` | 界面语言：`zh` `en` `ja` `ko` `es` `pt` `fr` `de` `ru` `it`（优先级最高） |
| `--no-color` | 禁用彩色输出（也尊重 `NO_COLOR` / `CLICOLOR=0` / `TERM=dumb`） |
| `--no-anim` | 禁用动态效果（进度条 / 扫光 / 逐行浮现），也尊重 `PSQC_NO_ANIM` |

`new` 的常用参数：

| 参数 | 说明 |
| --- | --- |
| `-d, --dir <DIR>` | 输出到指定父目录 |
| `-f, --force` | 目标非空也写入（同名文件覆盖） |
| `--dry-run` | 只打印将要生成的结构，不落盘 |
| `--git` | 生成后执行 `git init` |
| `-v, --var KEY=VALUE` | 覆盖变量，可多次，如 `-v group=com.acme` |
| `--desc <TEXT>` | 工程描述（写入 README / package.json 等，等价于 `-v description=...`） |
| `-y, --yes` | 不询问工程名，直接用模板默认名（脚本里建议加） |
| `--no-smart` | 文件夹模板：关闭智能名称替换（原样复制） |
| `--exclude <GLOB>` | 文件夹模板：额外忽略规则，可多次 |
| `--option <ID>` / `--opt <ID>` | 勾选模板可选项，可多次或逗号分隔，如 `--option redis,security` |
| `--all-options` | 打开模板的全部可选项 |
| `--run` | 生成后自动执行安装类步骤（`npm install` / `pip install` …） |
| `--run-all` | 连长驻命令（`npm run dev` / `cargo run`）也执行，隐含 `--run` |
| `--no-run` | 不询问、也不执行任何命令 |
| `-w, --wizard` | 创建向导：依次确认工程名 / 包名前缀 / 作者 / 描述 |
| `--auto-fix` | 失败时按诊断库自动修复并重试；缺工具用 winget 装 |
| `--no-tree` / `--json` | 不打印目录树 / 输出 JSON 结果（便于脚本调用；`--json` 不自动执行） |

### 生成后自动执行（`--run`）

创建完成后，psqc 会从模板的「下一步」里挑出**能识别的命令**直接跑，省得再手敲：

1. `cd xxx` —— 跳过（本来就在工程目录里）
2. `npm install` / `pip install -r …` / `cargo fetch` / `go mod tidy` —— 默认执行
3. `npm run dev` / `cargo run` / `uvicorn` / `docker compose up` —— 长驻进程，只在 `--run-all` 时执行
4. 构建、测试、代码生成 —— 同样只在 `--run-all` 时执行

行为约定：

- TTY 下默认问一句「要现在自动执行上面的步骤吗？[Y/n]」，回车即执行；管道 / CI 环境不询问。
- `--run` 不询问直接装依赖；`--run-all` 连长驻命令一起跑（会占住终端）；`--no-run` 什么都不跑。
- 只跑首词是已知工具的命令，中文说明、注释一律不当命令执行。
- 缺工具时**不硬跑**：打印「无法执行：找不到 go」+ 安装地址，其余步骤继续，退出码 0。
- 某步失败立刻停下（后面的步骤依赖它），打印退出码、常见原因、手动重试命令，退出码 1。
- 事后想补跑：`psqc run <模板> -d <目录>`（`--dev` 带上长驻命令，`--all` 带上构建/测试）。

```powershell
psqc vite-react shop --run          # 生成 + npm install
psqc python-flask api --run-all     # 生成 + 装依赖 + 起 dev server
psqc javaweb crm --no-run           # 只生成，命令自己来
psqc run vite-react -d shop         # 之后在 shop 里补跑依赖安装
```
#### 失败诊断与自动修复（`--auto-fix`）

失败时会去 `errors.toml` 里查关键词（内置 19 条规则 + `[winget]` 安装表）：

```
  ✗ npm install 失败  exit 1
  诊断 依赖包在 npm registry 里找不到
    · 当前 registry 是只读镜像，没同步这个包
    可以试：
      $ npm config set registry https://registry.npmjs.org
```

- `--auto-fix`：自动跑第一条 `fix`，然后**重试一次**；仍然失败照实报 exit code。
- 缺工具时用 `[winget]` 表自动装；`PSQC_ERRORS_FILE`、`%APPDATA%\psqc\errors.toml`、exe 同级、当前目录的 `errors.toml` 都会合并，同 id 以你的为准。
- 自己加规则只需在 `errors.toml` 里写 `[[rules]]`：`match` / `title` / `causes` / `fixes`。

#### 外置模板目录（和 exe 放一起，直接改）

模板不再编译进二进制，发行包里 `psqc.exe` 旁边就是 `templates/`。按顺序扫描，同名 id 后者覆盖前者：

1. `PSQC_TEMPLATES_DIR`（设了就只用它）
2. **exe 同级的 `templates/`**（发行版自带，直接编辑）
3. `%APPDATA%\psqc\templates\*.toml`（个人扩展）
4. 当前目录的 `templates\`（项目级覆盖）

把 exe 和 `templates\` 一起拷给别人，对方改 `.toml` 就能改模板、加模板；`psqc list` 会显示「内置 N · 自定义 M」。配置文件 `psqc.toml` 也在 exe 同级，改默认作者、groupId、语言等立即生效。

### 编译 / 启动快捷脚本（Windows + macOS/Linux）

每个生成出来的工程都会自动带一套快捷脚本，不用先打开 IDE，也不用记命令：

| 文件 | 作用 |
| --- | --- |
| `build.bat` / `build.sh` | 装依赖 + 编译（Rust/Go/Java/C++ 等会带对应构建命令） |
| `run.bat` / `run.sh` | 装依赖 + 启动开发服务 / 可执行程序 |
| `test.bat` / `test.sh` | 模板有测试命令时才生成 |
| `clean.bat` / `clean.sh` | 模板有清理命令时才生成 |

命令来源有两层：

1. 模板 `notes` 里的安装 / 构建 / 启动命令（会自动跳过 `cd`、`curl` 健康检查、中文说明和 `<安装路径>` 占位符）；
2. 再按生成出来的文件补生态默认值，例如 `package.json` 的 `scripts.build/dev`、`Cargo.toml`、`go.mod`、`pom.xml`、`CMakeLists.txt`、`pyproject.toml`、`pubspec.yaml` 等。

不同系统写法不同：Windows 是 `.bat`（`cd /d "%~dp0"`、`call`、`if errorlevel 1`），macOS/Linux 是 `.sh`（`set -e`、`cd "$(dirname "$0")"`，Unix 上自动加可执行位）。虚拟环境会按平台切换成 `.venv\Scripts\activate.bat` 或 `. .venv/bin/activate`，Gradle/Maven wrapper 也会切成 `gradlew.bat` / `./gradlew`。

```powershell
cd shop
.\build.bat        # Windows 构建
.\run.bat          # Windows 启动
```

```bash
cd shop
./build.sh         # macOS / Linux 构建
./run.sh           # macOS / Linux 启动
```

这些脚本是普通文件，生成后可以随手改；模板里如果已经有同名 `build.bat` / `run.sh`，psqc 会保留模板自带版本，不会覆盖。

## 3. 界面语言与多语言

界面文案支持 **10 种语言**：中文、English、日本語、한국어、Español、Português、Français、Deutsch、Русский、Italiano。

```bash
psqc lang              # 查看当前语言和可用列表
psqc lang en           # 切换为英文，并写入配置文件
psqc lang ja --temp    # 只在这一次运行生效，不改配置
psqc --lang de list    # 单次覆盖（优先级最高）
```

- **自动识别**：配置里默认 `language = "auto"`，会跟随系统语言（Windows 读 `GetUserDefaultUILanguage`，macOS / Linux 读 `LC_ALL` / `LANG`），识别不到时回退英文；`PSQC_LANG` 环境变量可覆盖。
- **TUI 内切换**：任意界面按 `Ctrl+L` 在 10 种语言间循环，立即重绘并写回配置（底部按键栏有提示）。
- **持久化**：`psqc lang` / `Ctrl+L` 会保留配置文件里的注释和自定义模板，只改 `[settings] language`；`--config` 指定的文件会被写回原位置。
- **覆盖范围**：TUI 全部界面、`list` / `search` / `info` 的标签、创建摘要、下一步提示、`lang` 命令；模板名称与说明也支持多语言，见下节。

### 模板内容多语言（`template.i18n`）

模板可以在自己的 TOML 里声明任意语言的名称 / 描述 / 后续提示，不需要改程序：

```toml
[[template]]
id = "java-web"
name = "Java Web（Spring Boot 3 + Maven，分层架构）"
description = "Spring Boot 3 + MyBatis + Maven 的标准分层结构……"
notes = ["cd {{project_name}}", "mvn spring-boot:run"]

[template.i18n.en]
name = "Java Web (Spring Boot 3 + Maven, layered)"
description = "Standard Spring Boot 3 + MyBatis + Maven layout……"
notes = ["cd {{project_name}}", "mvn spring-boot:run"]
```

可选项同样支持：

```toml
[[template.options]]
id = "redis"
name = "Redis 缓存"
description = "Spring Data Redis + StringRedisTemplate 配置"

[template.options.i18n.en]
name = "Redis cache"
description = "Spring Data Redis + StringRedisTemplate configuration"
notes = ["Redis enabled: connects to localhost:6379 by default"]
```

规则：

- 语言代码建议用 `zh`、`en`、`ja`、`ko`、`es`、`pt`、`fr`、`de`、`ru`、`it`；也接受 `en-US` / `en_US`，会按前缀匹配到 `en`。
- 查找顺序：精确语言 → 语言前缀 → `en` → 模板原文。没写翻译的模板保持原样，旧模板完全兼容。
- `Ctrl+L` / `psqc lang` 切换语言后立即生效，TUI 列表、预览、`list` / `search` / `info`、JSON 输出和生成时的 `{{description}}` 都会使用当前语言。
- 搜索会同时索引所有语言的名称与描述，所以中文界面也能用英文关键词搜到模板，反之亦然。
- 文件夹模板可在 `.psqc.toml` 里写同样的 `[i18n.en]`，`psqc pack` 会原样写入生成的模板。
- 内置 **154 个模板**均已补齐英文名称与描述；`notes` 未翻译时保留模板原文，不影响命令执行。

## 4. 终端体验

全青色主题（`#38BEC8`），命令行与 TUI 一致：

- **自适应配色**：真彩色 → 256 色 → 无颜色自动降级；Windows Terminal / VS Code 终端下色彩最好。
- **扫光开场**：生成时标题文字有渐变光带扫过（`· ✢ ✳ ✶ ✻ ✽` 旋转符号）。
- **平滑进度条**：`█░` 进度条 + 当前写入的文件名，行内刷新不刷屏；创建太快时也会保留一小段最短展示时间，避免闪一下就没了。
- **逐行浮现**：目录树一行一行「长」出来。
- **智能匹配会解释自己**：`「next-ap」按智能匹配选中了 next-app（拼写相近）`——不会悄悄换成别的模板；候选不唯一时列出全部候选让你挑。

交互式选择器（`psqc ui`）：

| 按键 | 作用 |
| --- | --- |
| `←` `→` | 切换模式：模板 / 收藏 / 最近（顶部页签会亮起） |
| 直接输入字符 | 实时搜索（中文/英文/拼音缩写都行） |
| `↑` `↓` / `PageUp` `PageDown` / `Home` `End` | 移动选中项 |
| `Enter` | 选中模板 → 进入工程名输入 → 回车创建 |
| `Ctrl+S` | 收藏 / 取消收藏当前模板（存到 `%APPDATA%\psqc\favorites.txt`） |
| `Esc` | 清空搜索；搜索为空时退出 |
| `Ctrl+U` | 清空搜索词 |
| `F2` | 切换到「输入文件夹路径当模板」 |
| `F3` | 把**当前目录**导入为可复用模板：编辑模板名 → `Enter` 保存，自动生成 ASCII id，重名自动加 `-2` 后缀；导入页 `Ctrl+B` 切换是否打包二进制 |
| `Ctrl+G`（命名页） | 切换是否 `git init` |
| `Ctrl+C` | 随时退出 |

底部状态栏常驻显示 `psqc v<版本>`；如果 24 小时内的检查发现新版本，会显示 `↑ vX.Y.Z 可用 · psqc update`。

宽屏为左右分屏（左列表 + 右预览：描述、标签、目录树），窄屏自动改成上下布局；窗口太小会提示放大。

### 跨平台包管理器

生成后自动执行、`doctor --fix`、`psqc pkg` 共用同一层适配：先探测本机**已经装好**的包管理器，再选对应包名。不需要用户记各个平台的命令。

| 平台 | 优先级 |
| --- | --- |
| Windows | winget → choco → scoop |
| macOS | brew（含 `--cask`） |
| Linux | yay / paru（AUR）→ pacman → apt → dnf → zypper → apk |

通用工具发布在 pip / cargo / npm 时也会走对应管理器（`uv`、`poetry`、`twine`、`pnpm`、`solc` …）。表里覆盖 60+ 工具（node / go / java / mvn / gradle / dotnet / php / ruby / cmake / docker / kubectl / terraform / godot / flutter，以及 gfortran / cobc / gnat / crystal / odin / v / dmd / scala / sbt / racket / swipl / nasm / vala 等偏门语言）。

```bash
psqc doctor              # 检查工具链，会显示本机可用的包管理器
psqc doctor --fix        # 缺什么就按当前系统装什么
psqc pkg go --dry-run    # 只看会执行哪条命令
psqc pkg go              # 直接装
```

找不到配方时不会硬猜，而是按 Windows / macOS / Debian / Fedora / Arch 分行给出安装命令。

### 检查更新

```bash
psqc version             # 当前版本 + 目标平台 + 模板数 + 更新状态
psqc update              # 联网检查（缓存 24 小时）
psqc update --force      # 忽略缓存
psqc update --download   # 下载当前平台压缩包到当前目录
```

Release 资产按平台命名（`psqc-x86_64-pc-windows-msvc.zip`、`psqc-aarch64-apple-darwin.tar.gz`、`psqc-x86_64-unknown-linux-musl.tar.gz` …），macOS / Linux 也可以直接：

```bash
curl -fsSL https://raw.githubusercontent.com/yxpil/psqc/main/scripts/install.sh | bash
```

三个平台的构建、测试、打包、发版由 GitHub Actions 完成（`.github/workflows/ci.yml` / `release.yml`）：打 tag 即自动编译 4 个目标并上传 Release。

## 5. 智能匹配与搜索

`psqc search`、`psqc new` 与 `psqc ui` 的实时过滤共用同一套打分：

- **fzf 风格模糊**：不只看「字符是否按顺序出现」，还奖励**连续命中的一段**和**命中在词首**。所以 `vtreact` 会优先落到 `vite-react`，而不是同样沾边的 `react-native-app`。
- **中文语序无关**：按字符二元组算覆盖率，`后台管理` 能命中描述里的「管理后台」，`数据 面板` 能命中 `python-streamlit`。
- **软 AND**：在语料里真有强命中的词必须都满足；`框架`、`项目` 这类哪儿都能蹭上的弱词只加分、不淘汰。严格 AND 落空时再退一步，按「命中词数 → 总分」给出候选，所以 `微服务 框架`、`游戏 框架` 也不会返回空。
- **中文同义词**：`前端 / 后端 / 桌面 / 小程序 / 游戏 / 文档 / 部署 / 嵌入式 / 区块链 / 安卓 / 苹果 / PyQt …` 自动映射到对应标签。
- **口语停用词**：`我想做一个 后端 项目` → 只保留 `后端`，不会因为「做」「一个」「项目」这种词把结果拉偏。
- **拼写纠错**：`next-ap` → `next-app`，`flaskk` → `flask`，`vtreact` → `vite-react`；编辑距离与模糊得分取较大值，明显领先时自动采用，否则列出候选让你选。
- **唯一前缀**：`psqc vit` 不行时给候选；唯一命中（如 `psqc rust-ax`）直接选中。
- **相关度排序**：精确 id > 别名 > 名称 > 标签/描述；同分时短 id 优先（`vite-react` 排 `react-native-app` 前面），搜索结果显示匹配原因与得分。

```bash
psqc search react            # 相关度排序列表
psqc search 微信 小程序       # 多个词叠加
psqc search vtreact          # 模糊：命中 vite-react
psqc search 数据 面板         # 中文语序无关（描述里写的是「数据面板」也能命中）
psqc new next-ap shop        # 纠错后直接生成（歧义时会列出候选）
```

## 6. 把文件夹当模板

任何文件夹都能直接当模板，不需要先打包：

```bash
psqc ./my-template my-new-project     # 直接以文件夹为模板生成
psqc info ./my-template               # 查看会生成哪些文件、忽略哪些
psqc ./my-template demo --dry-run     # 预演
```

规则：

1. **默认忽略**：`.git`、`node_modules`、`target`、`dist`、`build`、`.venv`、`__pycache__`、`.idea`、`.DS_Store` 等常见产物自动跳过；也尊重文件夹自带的 `.gitignore` 与 `.psqcignore`（支持 `!` 取反、`/` 目录规则、`**`）。
2. **智能名称替换**：文件夹名（`my-template`）及其 snake / pascal / camel 变体，在文本文件里按**词边界**替换成 `{{slug}}` / `{{snake}}` / `{{pascal}}` / `{{camel}}`、`{{project_name}}` 等变量；`package.json`、`Cargo.toml`、`README` 里硬编码的名字都会跟着新工程名走。二进制文件（图片、字体、压缩包）原样复制。`--no-smart` 可关闭替换。
3. **元数据文件 `.psqc.toml`**（可选，放在模板文件夹根目录）：

```toml
id = "my-template"
name = "我的模板"
language = "TypeScript"
aliases = ["mt"]
tags = ["frontend"]
default_name = "my-app"
description = "一句话说明"
exclude = ["docs/**", "*.log"]   # 额外忽略

[i18n.en]                        # 打包后写入 [template.i18n.en]
name = "My template"
description = "One-line summary"
notes = ["npm install", "npm run dev"]
```

4. **打包并注册成可复用模板**：

```bash
psqc pack ./my-template              # 输出 TOML 到 stdout
psqc pack ./my-template -o my.toml   # 写文件
psqc pack ./my-template -r           # 注册到 %APPDATA%\psqc\templates\my-template.toml
psqc pack ./my-template -r --binary  # 二进制文件也以 base64 一并打包
psqc my-template shop                # 注册后即可像内置模板一样使用
```

> 二进制文件默认不打包（只记录结构）；需要连图片/字体一起带走时加 `--binary`。

## 7. 内置模板（154 个）

> 生成永远不需要工具链（纯文本落盘）；只有 `composer` / `bundle` / `swift build` / `terraform` / `kubectl` / `docker compose` 这些运行步骤需要对应环境，`psqc doctor` 会列出本机缺什么。

### 依赖目录（`dependencies.toml`）

所有模板只写 `requires = ["node", "npm"]`，具体「是什么、要什么版本、去哪儿下载、各平台怎么装」统一放在 `dependencies.toml`（exe 同级一份，可直接改；二进制里保留默认兜底）。目前收录 **130 个工具**，包括运行时、编译器、交叉工具链、模拟器和冷门语言。

```toml
[[dependency]]
tool = "node"
name = "Node.js"
version = ">=20"
purpose = "用于 React / Vue / Node API 等模板"
url = "https://nodejs.org/"
winget = "OpenJS.NodeJS.LTS"
brew = "node"
apt = "nodejs"
# pip / cargo / npm 生态也可以写；没有包名的写 manual
```

常用命令：

```bash
psqc deps java-web          # 这个模板需要什么、本机有没有、怎么装
psqc deps --missing         # 只看当前机器缺的
psqc deps --all             # 连未被模板引用的条目一起看
psqc deps java-web --write  # 在当前目录生成 DEPENDENCIES.md
psqc doctor                 # 按模板汇总缺什么，并给出获取方式
```

`psqc pkg <工具>` 和 `doctor --fix` 会优先按 `dependencies.toml` 里的包名调用本机包管理器；没有对应包的冷门工具会显示官网和手动安装说明。

### 可选项扩展（`template.options`）

模板可以在 TOML 里声明可选依赖，创建时再决定要不要：

```bash
psqc new java-web shop --option redis,security,openapi
psqc new saas-api api --all-options
psqc                               # TUI 里选中模板后，空格勾选、回车继续
```

`psqc info java-web` 会列出全部可选项。配置写法：

```toml
[[template.options]]
id = "redis"
name = "Redis 缓存"
description = "Spring Data Redis + StringRedisTemplate"
default = false
requires = ["docker"]
notes = ["docker compose up -d redis"]

[template.options.files]
"src/main/java/{{package_path}}/config/RedisConfig.java" = "..."

[template.options.append."pom.xml"]
marker = "<!-- psqc:options -->"
content = """<dependency>...</dependency>"""
```

可选项支持：追加文件、追加空目录、按 marker 往已有文件插入片段、追加 `requires` 与 `notes`。不选任何项时只启用 `default = true` 的项；`--all-options` 全开；TUI 里全部取消则传 `none`。

### 后端 / API 服务

| ID | 语言 | 说明 | 别名 |
| --- | --- | --- | --- |
| `java-web` | Java | Java Web（Spring Boot 3 + Maven，分层架构） | `javaweb` `spring` `springboot` |
| `java-servlet` | Java | Java Web（传统 Servlet + JSP + WAR） | `servlet` `jsp` `javaweb-classic` |
| `java-web-gradle` | Java | Java Web（Spring Boot 3 + Gradle Kotlin DSL） | `javaweb-gradle` `spring-gradle` |
| `java-quarkus` | Java | Quarkus 3 API（RESTEasy Reactive + 原生可执行） | `quarkus` `java-native` |
| `java-multimodule` | Java | Java 多模块（Spring Boot 父工程） | `java-multi` `maven-multi` `spring-multi` |
| `java-library` | Java | Java 库（Maven 发布） | `javalib` `java-lib` `maven-lib` |
| `java-cli` | Java | Java 控制台应用（Maven + shade） | `javacli` `java-console` |
| `node-express` | TypeScript | Node.js + Express + TypeScript（分层 API） | `express` `node` `node-api-ts` |
| `node-api` | JavaScript | Node.js + Express（纯 JavaScript 轻量版） | `node-js` `express-js` `nodejs` |
| `node-cli` | TypeScript | Node CLI 工具 | `cli` `ncli` `npm-cli` |
| `fastify-api` | TypeScript | Fastify API（TypeScript） | `fastify` |
| `nest-api` | TypeScript | NestJS 10（模块化 API） | `nest` `nestjs` |
| `hono-api` | TypeScript | Hono API（边缘运行时） | `hono` `workers` `hono-edge` |
| `bun-elysia` | TypeScript | Bun + Elysia API | `elysia` `bun` `bun-api` |
| `graphql-api` | TypeScript | GraphQL API（Apollo Server 4 + TypeScript） | `graphql` `apollo` `apollo-server` |
| `cloudflare-worker` | TypeScript | Cloudflare Workers（Hono + Wrangler） | `worker` `cf-worker` `cloudflare` `edge` |
| `ts-lib` | TypeScript | TypeScript 库（tsup + vitest） | `tslib` `npm-lib` `library` |
| `go-api` | Go | Go API（标准布局 + net/http） | `go` `golang` `go-web` |
| `go-gin` | Go | Go Gin 后端 API | `gin` `go-rest` `golang-gin` |
| `go-cli` | Go | Go CLI 工具（cobra） | `gocli` `go-cobra` `cobra` |
| `go-echo` | Go | Go Echo 4 服务（中间件 + 优雅退出） | `echo` `golang-echo` |
| `go-grpc` | Go | Go gRPC（proto + protoc 脚本 + 健康检查） | `golang-grpc` `grpc-go` |
| `node-socketio` | TypeScript | Express + Socket.IO 实时服务（房间广播） | `socketio` `socket-io` `realtime` |
| `node-worker` | TypeScript | BullMQ 队列 Worker（Redis + 重试 + 并发） | `bullmq` `worker` `queue` |
| `rust-axum` | Rust | Rust Web 服务（Axum + Tokio） | `axum` `rust-web` `rust-server` |
| `rust-actix` | Rust | Rust Actix Web 服务 | `actix` `actix-web` `rust-actix-web` |
| `rust-grpc` | Rust | Rust gRPC 服务（tonic） | `tonic` `grpc` `rust-grpc` |
| `rust-macro` | Rust | 过程宏 crate（derive / 属性 / 函数宏 + trybuild） | `proc-macro` `derive` `rust-macro` |
| `flask` | Python | Flask（应用工厂 + Blueprint 分层） | `py-flask` `flask-app` |
| `fastapi` | Python | FastAPI（分层 + SQLAlchemy + 版本化路由） | `py-fastapi` `fast-api` |
| `django` | Python | Django 5（项目 + apps 目录约定） | `py-django` `dj` |
| `python-cli` | Python | Python CLI（Typer） | `py-cli` `typer` `python-cli` |
| `python-lib` | Python | Python 库（可发布） | `py-lib` `pylib` `pypackage` |
| `python-scrapy` | Python | Scrapy 爬虫工程（Item + Pipeline + 限速） | `scrapy` `spider` `crawler` |
| `python-ml` | Python | PyTorch 训练工程（配置驱动 + checkpoint + pytest） | `ml` `pytorch` `deep-learning` |
| `python-streamlit` | Python | Streamlit 数据面板（多页面 + 缓存 + 图表） | `streamlit` `data-app` |
| `php-slim` | PHP | PHP Slim 4 API（PSR-7 + PHPUnit） | `php` `slim` `php-api` |
| `ruby-sinatra` | Ruby | Ruby Sinatra 服务（RSpec + Rack） | `ruby` `sinatra` |
| `csharp-api` | C# | C# .NET Minimal API | `csharp` `dotnet` `aspnet` |
| `kotlin-ktor` | Kotlin | Kotlin Ktor 服务 | `kotlin` `ktor` |

### 前端 / Web / 站点

| ID | 语言 | 说明 | 别名 |
| --- | --- | --- | --- |
| `vite-react` | TypeScript | React + TypeScript + Vite（SPA） | `react` `vite` `vite-react-ts` |
| `vite-vue` | TypeScript | Vue 3 + TypeScript + Vite（Pinia + Router） | `vue` `vue3` `vite-vue-ts` |
| `next-app` | TypeScript | Next.js 15（App Router + TypeScript + Tailwind） | `next` `nextjs` `next-ts` |
| `nuxt-app` | TypeScript | Nuxt 3（Vue 全栈 SSR） | `nuxt` `nuxt3` `vue-ssr` |
| `remix-app` | TypeScript | Remix（React Router 风格全栈） | `remix` `remix-run` `rr7` |
| `solid-app` | TypeScript | SolidJS + Vite + TypeScript | `solid` `solidjs` `solid-ts` |
| `qwik-app` | TypeScript | Qwik + Vite（可恢复 SSR 框架） | `qwik` `qwik-vite` |
| `svelte-kit` | TypeScript | SvelteKit（Svelte + Vite） | `svelte` `sveltekit` |
| `angular-app` | TypeScript | Angular 18（Standalone） | `angular` `ng` |
| `astro-site` | TypeScript | Astro 内容站点 | `astro` `astro-blog` |
| `three-scene` | TypeScript | Three.js 3D 场景（Vite + TS） | `three` `threejs` `three-js` |
| `storybook-lib` | TypeScript | React 组件库（Vite 库模式 + Storybook + Vitest） | `component-lib` `ui-lib` `storybook` |
| `web-static` | HTML | 静态网页（HTML + CSS + JS） | `static` `html` `web-static` |
| `docs-vitepress` | TypeScript | VitePress 文档站 | `docs` `vitepress` `doc-site` |

### 桌面 / 浏览器扩展

| ID | 语言 | 说明 | 别名 |
| --- | --- | --- | --- |
| `tauri-app` | Rust | Tauri 2 桌面应用（React + Rust） | `tauri` `tauri-react` `desktop` |
| `electron-app` | TypeScript | Electron 桌面应用 | `electron` `electron-vite` |
| `java-javafx` | Java | JavaFX 21 桌面程序（maven 插件一键运行） | `javafx` `java-gui` |
| `rust-egui` | Rust | Rust 桌面应用（egui） | `egui` `eframe` `rust-gui` |
| `pyside-app` | Python | PySide6 桌面应用 | `pyside` `pyside6` `qt-python` |
| `cpp-qt` | C++ | C++ Qt6 桌面应用 | `qt` `qt6` `cpp-gui` |
| `cpp-lib` | C++ | header-only C++17 库（install/export + CTest） | `header-only` `cpp-header` |
| `chrome-ext` | TypeScript | Chrome 扩展（Manifest V3 + TypeScript） | `chrome-extension` `browser-extension` `mv3` |
| `vscode-ext` | TypeScript | VS Code 扩展（TypeScript） | `vscode` `vscode-extension` `vs-code` |
| `obsidian-plugin` | TypeScript | Obsidian 插件（TypeScript + esbuild） | `obsidian` `obsidian-ext` |

### 移动 / 小程序

| ID | 语言 | 说明 | 别名 |
| --- | --- | --- | --- |
| `react-native-app` | TypeScript | React Native（Expo + TypeScript） | `react-native` `expo` `rn` |
| `flutter-app` | Dart | Flutter 应用（Material 3） | `flutter` `dart` `flutter-app` |
| `android-compose` | Kotlin | Android Kotlin + Jetpack Compose | `android` `compose` `android-kotlin` |
| `swiftui-app` | Swift | SwiftUI 应用（SwiftUI 工程） | `swift` `swiftui` `ios-swift` |
| `swift-package` | Swift | Swift Package 库（SPM + XCTest） | `spm` `swiftpm` |
| `wechat-miniprogram` | JavaScript | 微信小程序（原生 JS） | `miniprogram` `wechat` `wx-miniprogram` |
| `uni-app` | TypeScript | uni-app（Vue 3 + Vite，多端发布） | `uniapp` `uni` `vue-uniapp` |

### 游戏

| ID | 语言 | 说明 | 别名 |
| --- | --- | --- | --- |
| `godot-game` | GDScript | Godot 4 游戏（GDScript） | `godot` `gdscript` `godot4` |
| `love2d-game` | Lua | LÖVE (Love2D) 游戏（Lua） | `love2d` `love` `lua-game` |
| `pygame-game` | Python | Pygame 2D 游戏（Python） | `pygame` `python-game` `py-game` |
| `raylib-game` | C++ | raylib C++ 游戏（CMake） | `raylib` `cpp-raylib` `c-game` |
| `bevy-game` | Rust | Bevy 游戏（Rust ECS） | `bevy` `rust-game` `bevy-game` |

### WebAssembly / SaaS

| ID | 语言 | 说明 | 别名 |
| --- | --- | --- | --- |
| `wasm-app` | Rust | Rust/WASM 应用（wasm-bindgen + Vite + PWA/Docker 选项） | `wasm-web` `rust-wasm-app` |
| `wasm-edge` | Rust | Cloudflare Workers 边缘函数（KV/Cron/CORS 选项） | `workers-rust` `edge-function` |
| `saas-api` | Rust | 多租户 SaaS API（Axum + SQLx + PostgreSQL） | `saas` `multi-tenant` |
| `saas-dashboard` | TypeScript | SaaS 控制台（React + Vite + 图表/账单/设置） | `saas-web` `saas-console` |

### 系统 / 嵌入式 / 其他语言

| ID | 语言 | 说明 | 别名 |
| --- | --- | --- | --- |
| `wasm-rust` | Rust | Rust → WebAssembly（wasm-bindgen + Vite 演示页） | `wasm` `wasm-bindgen` `rust-wasm` |
| `platformio-esp32` | C++ | PlatformIO ESP32 固件（Arduino 框架） | `esp32` `platformio` `pio` |
| `arduino-sketch` | Arduino | Arduino 草图（C++） | `arduino` `ino` `avr` |
| `zig-cli` | Zig | Zig 命令行工具 | `zig` `zig-cli` |
| `nim-cli` | Nim | Nim 命令行工具 | `nim` `nim-cli` `nimble` |
| `c-project` | C | C 项目（CMake） | `c` `c11` `cmake-c` |
| `cpp-cmake` | C++ | C++（CMake + CTest + 严格警告） | `cpp` `cmake` `cxx` |
| `rust-cli` | Rust | Rust 命令行工具（clap + anyhow） | `rust` `rust-bin` `cli-rs` |
| `rust-lib` | Rust | Rust 库（lib + examples + bench） | `rust-library` `crate` |
| `rust-workspace` | Rust | Rust Workspace（多 crate 单仓） | `workspace` `rust-mono` |
| `rust-embedded` | Rust | RP2040 / Pico 固件（embassy + probe-rs） | `rp2040` `embassy` `mcu` |

### 偏门语言（lang-exotic.toml）

| ID | 语言 | 说明 | 别名 |
| --- | --- | --- | --- |
| `fortran-cli` | Fortran | 科学计算 CLI（模块化 + Makefile + 断言测试） | `fortran` `f90` `f95` |
| `cobol-cli` | COBOL | GnuCOBOL 批处理（COPY 副本 + 顺序记录） | `cobol` `gnucobol` |
| `ada-cli` | Ada | Ada 2012 + Alire（GNAT 严格编译） | `ada` `gnat` `alire` |
| `elixir-phoenix` | Elixir | Phoenix 风格 Web（Plug + ExUnit） | `elixir` `phoenix` |
| `erlang-otp` | Erlang | OTP 应用（gen_server + rebar3 + EUnit） | `erlang` `otp` `rebar3` |
| `haskell-cli` | Haskell | Cabal 分层（lib + exe + hspec） | `haskell` `ghc` `cabal` |
| `ocaml-cli` | OCaml | Dune 工程（bin/lib/test + Alcotest） | `ocaml` `dune` `opam` |
| `fsharp-app` | F# | .NET 8 控制台（Domain 模块 + Result） | `fsharp` `f-sharp` |
| `crystal-web` | Crystal | Kemal HTTP 服务（shards + spec） | `crystal` `kemal` |
| `odin-cli` | Odin | Odin 命令行（-vet 严格检查） | `odin` `odinlang` |
| `vlang-cli` | V | V 命令行（v.mod + 断言测试） | `vlang` `v` `v-lang` |
| `julia-script` | Julia | Julia 计算项目（Project.toml + runtests.jl） | `julia` `julialang` |
| `perl-app` | Perl | 现代 Perl（cpanfile + Test::More） | `perl` `cpanm` |
| `prolog-app` | Prolog | SWI-Prolog 规则库（plunit 测试） | `prolog` `swipl` |
| `racket-app` | Racket | Racket 包（info.rkt + rackunit） | `racket` `raco` |
| `tcl-app` | Tcl | Tcl 工具脚本（tcltest 用例） | `tcl` `tclsh` |
| `d-lang` | D | D + dub（unittest 内建） | `dlang` `d` `dub` |
| `scala-sbt` | Scala | sbt + Scala 3（ScalaTest） | `scala` `sbt` |
| `groovy-app` | Groovy | Gradle + Groovy 应用（JUnit 5） | `groovy` `gradle-groovy` |
| `solidity-contract` | Solidity | Foundry 合约（fuzz 测试 + 部署脚本） | `solidity` `foundry` |
| `asm-nasm` | Assembly | x86-64 NASM（Makefile 链接） | `asm` `nasm` `assembly` |
| `vala-gtk` | Vala | Vala + GTK4 + Meson | `vala` `gtk-vala` |

### 复古汇编 / 老平台（legacy-asm.toml）

| ID | 平台 | 说明 | 别名 |
| --- | --- | --- | --- |
| `masm-dos` | x86 DOS | MASM 6.11 的 16 位 DOS `.COM`（TINY 模型 + build.bat） | `masm` `dos-asm` `msdos` |
| `tasm-dos` | x86 DOS | Borland TASM / TLINK 16 位工程 | `tasm` `tlink` `borland` |
| `dos-com` | x86 DOS | NASM 16 位 `.COM` + Makefile + DOSBox 配置 | `nasm16` `dos` `com` |
| `asm-8086-boot` | x86 实模式 | 8086 引导扇区（512 字节，QEMU 直接启动） | `boot` `bootloader` `mbr` `8086` |
| `asm-6502` | 6502 | cc65 工具链通用 ROM（$8000 起，含向量表） | `6502` `cc65` `ca65` |
| `asm-nes` | NES / 6502 | iNES 头 + PPU 初始化 + 调色板 + 命名表 | `nes` `famicom` `6502-nes` |
| `asm-c64` | Commodore 64 | ACME 汇编 PRG，BASIC `SYS 2061` 引导 | `c64` `commodore` `acme` |
| `asm-z80` | ZX Spectrum | sjasmplus 生成 `.sna` 快照，ROM 打印例程 | `z80` `zx` `spectrum` `sjasmplus` |
| `asm-68000` | Motorola 68000 | vasm68k 裸机二进制 + S-record | `68000` `m68k` `vasm` `amiga` |
| `asm-arm32` | ARM32 | arm-none-eabi 裸机，QEMU versatilepb PL011 串口 | `arm32` `arm-asm` `versatilepb` |
| `asm-mips` | MIPS32 | mips-linux-gnu 裸机，QEMU malta 16550 串口 | `mips` `mips32` `malta` |
| `asm-gameboy` | Game Boy | RGBDS（rgbasm/link/rgbfix），清 VRAM + 开 LCD | `gameboy` `gb` `rgbds` `dmg` |

### 工程化 / Monorepo / CI

| ID | 语言 | 说明 | 别名 |
| --- | --- | --- | --- |
| `github-actions` | YAML | GitHub Actions 工作流合集（CI / 发布 / 依赖机器人） | `actions` `ci` `workflow` |
| `turborepo` | TypeScript | Turborepo Monorepo（pnpm workspace） | `turbo` `monorepo` `pnpm-turbo` `mono` |
| `monorepo-pnpm` | TypeScript | pnpm Monorepo（Turborepo） | `pnpm-mono` `ts-mono` `workspace-ts` |
| `docker-stack` | Docker | Compose 全栈（Node + PG + Redis + Nginx） | `docker` `docker-compose` `stack` |
| `terraform` | HCL | Terraform 基础设施（变量校验 + S3 私有桶示例） | `tf` `iac` `infra` |
| `k8s-kustomize` | YAML | Kustomize 多环境（base + dev/prod overlay） | `k8s` `kubernetes` `kustomize` |

## 8. 变量与自动识别

模板里用 `{{变量}}` 占位，生成时按工程名推导：

| 变量 | `my-app` 的结果 | 用途 |
| --- | --- | --- |
| `{{project_name}}` / `{{name}}` | `my-app` | 展示名、README |
| `{{slug}}` / `{{artifact_id}}` | `my-app` | 目录名、包名、artifactId |
| `{{snake}}` / `{{snake_case}}` / `{{module_name}}` | `my_app` | crate 名、Python 模块、库名 |
| `{{snake_upper}}` | `MY_APP` | 环境变量、宏常量 |
| `{{pascal}}` / `{{pascal_case}}` | `MyApp` | 类名、组件名 |
| `{{camel}}` / `{{camel_case}}` | `myApp` | 变量名、函数名 |
| `{{package}}` / `{{package_name}}` | `com.example.myapp` | Java 包名 |
| `{{package_path}}` | `com/example/myapp` | Java 目录 |
| `{{group}}` | `com.example` | groupId / 组织 |
| `{{author}}` | 系统账户名（可含中文） | README、文件头 |
| `{{author_ascii}}` | `Zhang San` | 需要英文署名的地方 |
| `{{author_slug}}` | `zhang-san` | npm scope、包名 |
| `{{email}}` | `zhang-san@example.com` | 元信息，留空自动生成 |
| `{{description}}` / `{{desc}}` | 模板描述，可用 `--desc` 覆盖 | README、package.json |
| `{{license}}` `{{version}}` | `MIT` / `0.1.0` | 元信息 |
| `{{template}}` | `vite-react` | 模板 id |
| `{{year}}` `{{date}}` | `2026` / `2026-12-20` | 本地时区的日期 |
| `{{time}}` `{{datetime}}` `{{timestamp}}` | `14:03:51` … | 精确到秒的时间 |

自动识别与交互：

- **账户名**：`author = ""` 或 `"auto"` 时自动取系统登录账户（自动去掉 `域\` 前缀）。
- **中文转拼音**：账户名或工程名含汉字时自动转写——`我的应用` → `wo-de-ying-yong`，拼音再参与包名、crate 名、slug 计算，所以 `psqc javaweb 我的应用` 也能生成合法的 `com.example.wodeyingyong`。
- **时间**：取本地时区（不是 UTC），跨零点的日期也正确。
- **工程名**：省略时交互询问 `工程名 [默认名]:`，直接回车用默认值；非终端环境（管道、CI）自动用默认值，`-y` 可显式跳过询问。
- **同名避让**：名字是默认推导出来、且目标目录已存在且非空时，自动改用 `name-2` 并提示（显式指定名字或 `--force` 不避让）。

不确定的占位符会原样保留（Jinja / Vue / WXML 的 `{{ title }}`、`{{ count }}` 因此不会被破坏），只有「拼错一个字」时才会提示。

## 9. 同步、历史与撤销

```bash
psqc sync javaweb              # 当前目录按 javaweb 模板补齐缺失文件
psqc sync vite-react -d ../web --dry-run   # 只看差异
psqc sync vite-react --overwrite           # 连内容不同的文件一起覆盖
psqc history                   # 最近 15 次生成记录
psqc undo --dry-run            # 预览会删除什么
psqc undo -y                   # 执行撤销
```

- `sync` 是**幂等**的：已有且内容相同的文件记为 `same` 跳过；缺失的 `added`；内容不同的 `differs` 默认保留（保护你的修改），加 `--overwrite` 才覆盖。
- `undo` 只删除**上次生成时由 psqc 写入、且现在仍然存在**的文件，然后清理变空的目录；你自己后来新增或改动的文件不会动。历史记录在 `%APPDATA%\psqc\history.json`。

## 10. 自定义模板

配置加载：先读 exe 同级的 `psqc.toml`（发行版默认），再用 `--config` > `PSQC_CONFIG` > `%APPDATA%\psqc\psqc.toml` > 当前目录 `psqc.toml` 覆盖。
模板目录（按优先级）：`PSQC_TEMPLATES_DIR` > **exe 同级 `templates\`** > `%APPDATA%\psqc\templates\` > **当前目录 `templates\`**；后面的目录覆盖前面同 id 的模板，`psqc pack ... -r` 写的是 `%APPDATA%` 那一份。

```toml
[settings]
author = "Admin"
group = "com.example"     # Java 包名前缀
license = "MIT"
git_init = false
gitkeep = true            # 空目录写 .gitkeep

[[template]]
id = "notes"
name = "Markdown 笔记库"
language = "Markdown"
aliases = ["md"]
tags = ["docs"]
default_name = "notes"
requires = []
description = "按 PARA 组织的笔记目录"
dirs = ["inbox", "projects", "areas", "resources", "archive"]
notes = ["用任意 Markdown 编辑器打开"]

[template.files]
"README.md" = '''
# {{project_name}}

{{description}}

创建于 {{date}}，作者 {{author}}。
'''
```

**同名 id 覆盖发行版模板**，新 id 就是扩展模板。改完直接 `psqc notes` 即可，不需要重新编译。

## 11. 代码结构

```
src/
├── main.rs      子命令实现（new/run/list/search/info/ui/pack/sync/history/undo/doctor/config/export）
├── cli.rs       clap 命令与参数定义
├── model.rs     Settings / Template / Defaults 数据模型
├── config.rs    配置加载与合并（exe 同级模板 → 用户模板目录 → 当前目录 → 用户配置）
├── smart.rs     智能匹配：同义词、停用词、子序列模糊、编辑距离纠错
├── folder.rs    文件夹模板：忽略规则、智能名称替换、打包/注册
├── scaffold.rs  生成计划、路径安全校验、落盘、sync
├── shortcuts.rs 生成跨平台 build/run/test/clean 快捷脚本（notes + 文件特征推断）
├── history.rs   生成历史与安全撤销
├── anim.rs      终端动效：spinner、扫光、进度条、逐行浮现
├── tui.rs       Ratatui 交互式选择器
├── runner.rs    生成后自动执行「下一步」：步骤识别、工具预检、失败诊断、自动修复
├── pkg.rs       跨平台包管理器：winget/choco/scoop/brew/apt/dnf/pacman/yay/paru/zypper/apk/pip/cargo/npm
├── update.rs    版本检查与下载（curl + 24h 缓存，零 HTTP 依赖）
├── cmd_extra.rs pkg / version / update 三个子命令的实现
├── tree.rs      目录树渲染
├── vars.rs      工程名派生、日期、占位符渲染、拼写建议
└── ui.rs        ANSI 配色、256/TrueColor 自适应、对齐
templates/
├── java.toml  frontend.toml  node.toml  python.toml  rust.toml  go.toml  cpp.toml  static.toml
├── web-modern.toml  desktop-ext.toml  bun-edge.toml  mobile.toml  games.toml  systems.toml
├── backend-ext.toml  realtime.toml  data-ai.toml  infra-ext.toml  lang-ext.toml
├── lang-exotic.toml  …偏门语言（Fortran / COBOL / Ada / Elixir / Haskell / Solidity …）
└── nuxt-app.toml  svelte-kit.toml  astro-site.toml  …（一个模板一个文件也可，随你拆）
errors.toml       错误诊断库：失败原因解释 + 修复命令 + winget 包 ID（exe 同级可覆盖）
psqc.toml        全局设置 + 自定义模板示例（exe 同级可改）
dependencies.toml 130 个工具的获取方式（exe 同级可覆盖）
```

数据流：`参数 → 智能匹配 → 变量表（Vars）→ 渲染路径与内容 → Plan → 校验 → 写入（带进度）→ 摘要/树 → 历史记录 → 可选：执行后续步骤`。模板、默认配置、依赖目录都在 exe 同目录，拷走整个文件夹就能在任意机器上用，也能直接改 TOML。

## 12. 开发

```bash
cargo test                                 # 单元测试（变量、路径安全、忽略规则、匹配打分、TUI 输入…）
powershell -File scripts/smoke-test.ps1    # 逐个生成 115 个模板并检查残留占位符
cargo clippy --all-targets -- -D warnings
```

CI（`.github/workflows/ci.yml`）在 Windows / macOS / Linux 三个平台跑 clippy、单元测试和「生成 javaweb / go-api / vite-react / flask / rust-cli / cobol-cli 再检查目录与占位符」的冒烟；打 tag 时 `release.yml` 交叉编译 4 个目标并自动挂到 Release。

新增模板：在 exe 同级的 `templates/` 下放一个 `.toml`（`[[template]]` 数组），重启 `psqc` 即生效，无需改 Rust 代码、也无需重编译。

许可证：MIT。
