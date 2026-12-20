//! 生成后自动执行「下一步」：装依赖、起服务，并在遇到阻碍时说明原因。
//!
//! 设计原则：
//! - 只跑**能明确识别**的命令（首词是已知工具），中文说明、注释一律跳过；
//! - 默认只跑安装类步骤；长驻进程（`npm run dev`、`cargo run`）需要显式 `--run-all`；
//! - 缺工具时**不硬跑**，直接给出安装方式；`--auto-fix` 时用 winget 尝试自动装；
//! - 失败时查 `errors.toml` 诊断库解释原因，`--auto-fix` 会尝试修复并重试一次。

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::Result;
use serde::Deserialize;

use crate::ui::Ui;

/// 编译进二进制的诊断库；用户可在配置目录追加同名文件扩展
const BUILTIN_ERRORS: &str = include_str!("../errors.toml");

/// 步骤类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// `cd xxx`：工作目录已经是新工程，执行时忽略
    Navigate,
    /// 装依赖：`npm install`、`pip install -r …`
    Install,
    /// 长驻进程：`npm run dev`、`cargo run`、`docker compose up`
    Dev,
    /// 构建、测试、代码生成
    Other,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub command: String,
    pub phase: Phase,
    pub tool: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// 是否执行长驻进程
    pub include_dev: bool,
    /// 是否执行构建/测试等其余命令
    pub include_other: bool,
    /// 失败诊断后自动修复、缺工具时尝试 winget 安装
    pub auto_fix: bool,
    /// 失败提示里给出的重试入口
    pub retry: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub ran: usize,
    pub failed: usize,
    pub blocked: usize,
    pub skipped: usize,
    pub fixed: usize,
    pub elapsed_ms: u128,
    pub errors: Vec<String>,
}

impl Outcome {
    pub fn has_problem(&self) -> bool {
        self.failed > 0 || self.blocked > 0
    }
}

// ---------------------------------------------------------------- 诊断库

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Rules {
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub winget: HashMap<String, String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Rule {
    #[serde(default)]
    pub id: String,
    #[serde(default, rename = "match")]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub causes: Vec<String>,
    #[serde(default)]
    pub fixes: Vec<String>,
}

impl Rule {
    fn matches(&self, text: &str) -> bool {
        let lower = text.to_lowercase();
        self.patterns
            .iter()
            .any(|p| !p.trim().is_empty() && lower.contains(&p.to_lowercase()))
    }
}

fn rule_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("PSQC_ERRORS_FILE") {
        if !p.is_empty() {
            out.push(PathBuf::from(p));
        }
    }
    if let Some(d) = crate::config::config_dir() {
        out.push(d.join("errors.toml"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            out.push(parent.join("errors.toml"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("errors.toml"));
    }
    out
}

/// 加载内置诊断库 + 用户追加的规则（同 id 时用户覆盖）
pub fn load_rules() -> Rules {
    let mut all: Rules = toml::from_str(BUILTIN_ERRORS).unwrap_or_default();
    for p in rule_files() {
        let Ok(text) = std::fs::read_to_string(&p) else {
            continue;
        };
        let Ok(extra) = toml::from_str::<Rules>(&text) else {
            continue;
        };
        for r in extra.rules {
            if let Some(slot) = all.rules.iter_mut().find(|x| x.id == r.id) {
                *slot = r;
            } else {
                all.rules.push(r);
            }
        }
        all.winget.extend(extra.winget);
    }
    all
}

/// 命令首词 → winget 包 ID
pub fn winget_id<'a>(rules: &'a Rules, tool: &str) -> Option<&'a String> {
    rules.winget.get(tool)
}

/// 认得出来的命令首词（其余的一律当说明文字，不执行）
const TOOLS: &[&str] = &[
    "node",
    "npm",
    "npx",
    "pnpm",
    "yarn",
    "bun",
    "deno",
    "python",
    "python3",
    "py",
    "pip",
    "pip3",
    "uv",
    "poetry",
    "pipenv",
    "conda",
    "mamba",
    "cargo",
    "rustup",
    "go",
    "java",
    "javac",
    "mvn",
    "mvnw",
    "gradle",
    "gradlew",
    "composer",
    "php",
    "ruby",
    "bundle",
    "gem",
    "pod",
    "dotnet",
    "flutter",
    "dart",
    "swift",
    "swiftc",
    "xcodebuild",
    "cmake",
    "make",
    "ninja",
    "gcc",
    "g++",
    "clang",
    "meson",
    "bazel",
    "docker",
    "docker-compose",
    "kubectl",
    "terraform",
    "tofu",
    "helm",
    "ansible",
    "pio",
    "platformio",
    "arduino-cli",
    "godot",
    "love",
    "zig",
    "nim",
    "nimble",
    "git",
    "hugo",
    "jekyll",
    "mkdocs",
    "sphinx-build",
    "jupyter",
    "streamlit",
    "uvicorn",
    "gunicorn",
    "flask",
    "scrapy",
    "pytest",
    "vitest",
    "jest",
    "tsc",
    "vite",
    "next",
    "nuxt",
    "astro",
    "ng",
    "remix",
    "expo",
    "eas",
    "tar",
    "unzip",
    "curl",
    "wget",
    "psqc",
    "lua",
    "luarocks",
    "perl",
    "cpanm",
    "ghc",
    "cabal",
    "stack",
    "ocaml",
    "opam",
    "dune",
    "erl",
    "rebar3",
    "mix",
    "elixir",
    "julia",
    "rscript",
    "gfortran",
    "f77",
    "cobc",
    "gnat",
    "gnatmake",
    "alr",
    "crystal",
    "shards",
    "odin",
    "v",
    "dmd",
    "dub",
    "ldc2",
    "scala",
    "sbt",
    "groovy",
    "racket",
    "raco",
    "tclsh",
    "wish",
    "swipl",
    "solc",
    "forge",
    "anchor",
    "nasm",
    "yasm",
    "as",
    "ballerina",
    "vala",
];

const NAV_PREFIXES: &[&str] = &["cd ", "cd/", "cd.."];

/// 长驻进程的识别特征（命中后默认不执行）
const DEV_HINTS: &[&str] = &[
    "run dev",
    "run serve",
    "npm start",
    "yarn start",
    "pnpm dev",
    "pnpm start",
    "bun dev",
    "bun start",
    "cargo run",
    "cargo watch",
    "go run",
    "dotnet run",
    "dotnet watch",
    "flutter run",
    "swift run",
    "spring-boot:run",
    "bootrun",
    "uvicorn ",
    "gunicorn ",
    "flask run",
    "manage.py runserver",
    "streamlit run",
    "docker compose up",
    "docker-compose up",
    "hugo server",
    "vitepress dev",
    "docusaurus start",
    "ng serve",
    "expo start",
    "godot ",
    "love .",
    "zig build run",
    "http.server",
    "jupyter lab",
    "jupyter notebook",
    "jekyll serve",
    "mkdocs serve",
    "phx.server",
    "v run",
    "alr run",
    "dub run",
    "odin run",
    "mix run --no-halt",
];

/// 安装 / 拉取依赖的特征
const INSTALL_HINTS: &[&str] = &[
    "install",
    "npm ci",
    "yarn add",
    "pnpm add",
    "pip install",
    "pip3 install",
    "poetry install",
    "uv sync",
    "uv pip",
    "pipenv install",
    "cargo fetch",
    "composer install",
    "bundle install",
    "gem install",
    "go mod download",
    "go mod tidy",
    "dotnet restore",
    "flutter pub get",
    "swift package resolve",
    "pod install",
    "conan install",
    "vcpkg install",
    "pio pkg install",
    "arduino-cli core install",
    "luarocks install",
    "cpanm ",
    "opam install",
    "dune build",
    "mix deps.get",
    "rebar3 get-deps",
    "shards install",
    "dub fetch",
    "sbt update",
    "raco pkg install",
    "stack build",
    "cabal update",
    "alr get",
];

fn first_token(cmd: &str) -> Option<&str> {
    cmd.split_whitespace().next()
}

fn normalize_tool(token: &str) -> String {
    let base = token
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(token)
        .to_ascii_lowercase();
    base.strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".cmd"))
        .or_else(|| base.strip_suffix(".bat"))
        .unwrap_or(&base)
        .to_string()
}

impl Step {
    /// 从模板的 `notes` 里识别一条可执行步骤；无法识别返回 None（当作说明）
    pub fn parse(note: &str) -> Option<Step> {
        let command = note.trim();
        if command.is_empty() || command.starts_with('#') || command.starts_with("//") {
            return None;
        }
        let lower = command.to_ascii_lowercase();

        if NAV_PREFIXES.iter().any(|p| lower.starts_with(p)) {
            return Some(Step {
                command: command.to_string(),
                phase: Phase::Navigate,
                tool: None,
            });
        }

        let token = first_token(command)?;
        let looks_like_script = token.starts_with("./") || token.starts_with(".\\");
        let tool = normalize_tool(token);
        let known = TOOLS.iter().any(|t| t.eq_ignore_ascii_case(tool.as_str()));
        if !looks_like_script && !known {
            return None;
        }

        let phase = if DEV_HINTS.iter().any(|h| lower.contains(h)) {
            Phase::Dev
        } else if INSTALL_HINTS.iter().any(|h| lower.contains(h)) {
            Phase::Install
        } else {
            Phase::Other
        };

        Some(Step {
            command: command.to_string(),
            phase,
            tool: Some(tool),
        })
    }
}

pub(crate) fn which(tool: &str) -> bool {
    #[cfg(windows)]
    {
        Command::new("where")
            .arg(tool)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        Command::new("sh")
            .arg("-c")
            .arg(format!("command -v {tool}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

/// 缺工具时的安装提示
pub fn install_hint(tool: &str) -> &'static str {
    match tool {
        "node" | "npm" | "npx" | "pnpm" | "yarn" | "bun" => {
            "安装 Node.js：https://nodejs.org（winget install OpenJS.NodeJS.LTS）"
        }
        "python" | "python3" | "py" | "pip" | "pip3" | "uv" | "poetry" | "pipenv" => {
            "安装 Python：https://python.org（winget install Python.Python.3.12）"
        }
        "cargo" | "rustup" => "安装 Rust：https://rustup.rs",
        "go" => "安装 Go：https://go.dev/dl/（winget install GoLang.Go）",
        "java" | "javac" | "mvn" | "mvnw" | "gradle" | "gradlew" => {
            "安装 JDK 17+ 与 Maven / Gradle：https://adoptium.net"
        }
        "composer" | "php" => "安装 PHP + Composer：https://getcomposer.org",
        "ruby" | "bundle" | "gem" | "pod" => "安装 Ruby：https://rubyinstaller.org",
        "dotnet" => "安装 .NET SDK：https://dot.net（winget install Microsoft.DotNet.SDK.8）",
        "flutter" | "dart" => "安装 Flutter：https://flutter.dev",
        "docker" | "docker-compose" => "安装 Docker Desktop：https://docker.com",
        "terraform" | "tofu" => "安装 Terraform：https://developer.hashicorp.com/terraform/install",
        "kubectl" => "安装 kubectl：https://kubernetes.io/docs/tasks/tools/",
        "helm" => "安装 Helm：https://helm.sh/docs/intro/install/",
        "swift" | "swiftc" | "xcodebuild" => "安装 Swift 工具链（Windows 版：https://swift.org）",
        "cmake" | "make" | "ninja" => "安装 CMake / make / ninja（winget install Kitware.CMake）",
        "pio" | "platformio" => "pip install platformio",
        "arduino-cli" => "安装 arduino-cli：https://arduino.github.io/arduino-cli/",
        "godot" => "安装 Godot：https://godotengine.org",
        "love" => "安装 LÖVE：https://love2d.org",
        "zig" => "安装 Zig：https://ziglang.org/download/（winget install zig.zig）",
        "nim" | "nimble" => "安装 Nim：https://nim-lang.org/install.html",
        "lua" | "luarocks" => "安装 Lua + LuaRocks：https://luarocks.org",
        "perl" | "cpanm" => "安装 Strawberry Perl：https://strawberryperl.com",
        "rscript" => "安装 R：https://cran.r-project.org",
        "julia" => "安装 Julia：https://julialang.org/downloads/",
        "ghc" | "cabal" | "stack" => "安装 GHCup（含 ghc / cabal / stack）：https://www.haskell.org/ghcup/",
        "ocaml" | "opam" | "dune" => "安装 OCaml + opam：https://ocaml.org/install",
        "erl" | "erlang" | "rebar3" => "安装 Erlang OTP：https://www.erlang.org/downloads",
        "elixir" | "mix" => "安装 Elixir：https://elixir-lang.org/install.html",
        "gfortran" | "f77" => "安装 gfortran：MSYS2（winget install MSYS2.MSYS2）里 pacman -S mingw-w64-x86_64-gcc-fortran",
        "cobc" => "安装 GnuCOBOL：MSYS2 里 pacman -S mingw-w64-x86_64-gnucobol",
        "gnat" | "gnatmake" | "alr" => "安装 GNAT / Alire（Ada）：https://alire.ada.dev",
        "crystal" | "shards" => "安装 Crystal：https://crystal-lang.org/install/",
        "odin" => "安装 Odin：https://odin-lang.org/docs/install/",
        "v" => "安装 V 语言：https://vlang.io",
        "dmd" | "dub" | "ldc2" => "安装 D 语言（dmd / dub）：https://dlang.org/download.html",
        "scala" | "sbt" => "安装 Scala + sbt：https://www.scala-lang.org/download/",
        "groovy" => "安装 Groovy：https://groovy-lang.org/install.html",
        "racket" | "raco" => "安装 Racket：https://racket-lang.org/download/",
        "tclsh" | "wish" => "安装 Tcl/Tk：https://www.tcl.tk/software/tcltk/",
        "swipl" => "安装 SWI-Prolog：https://www.swi-prolog.org/download/stable",
        "solc" | "forge" | "anchor" => "安装 Foundry / Solidity 工具链：https://getfoundry.sh",
        "nasm" | "yasm" | "as" => "安装 NASM：https://www.nasm.us",
        "vala" => "安装 Vala（MSYS2: pacman -S mingw-w64-x86_64-vala）",
        _ => "请先安装该工具，再重跑本步骤",
    }
}

fn shell(command: &str) -> Command {
    #[cfg(windows)]
    {
        // 用 raw_arg 自己拼命令行：/D 关掉 AutoRun，/S 让 cmd 只剥最外层引号，
        // 否则 `node -e "..."` 里的引号会被 cmd 吃掉，命令静默失败。
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.raw_arg(format!("/D /S /C \"{command}\""));
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("sh");
        c.arg("-c").arg(command);
        c
    }
}

fn spawn_reader<R: Read + Send + 'static>(
    r: R,
    to_stderr: bool,
) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        use std::io::BufRead;
        let reader = std::io::BufReader::new(r);
        let mut collected = String::new();
        for line in reader.split(b'\n').map_while(std::result::Result::ok) {
            let text = String::from_utf8_lossy(&line)
                .trim_end_matches('\r')
                .to_string();
            if to_stderr {
                eprintln!("{text}");
            } else {
                println!("{text}");
            }
            if collected.len() < 48 * 1024 {
                collected.push_str(&text);
                collected.push('\n');
            }
        }
        collected
    })
}

/// 执行一条命令：输出实时透传，同时收集尾部文本用于诊断
pub(crate) fn run_streaming(root: &Path, command: &str) -> Result<(Option<i32>, String)> {
    let mut child = shell(command)
        .current_dir(root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut handles = Vec::new();
    if let Some(out) = child.stdout.take() {
        handles.push(spawn_reader(out, false));
    }
    if let Some(err) = child.stderr.take() {
        handles.push(spawn_reader(err, true));
    }
    let status = child.wait()?;
    let mut text = String::new();
    for h in handles {
        if let Ok(s) = h.join() {
            text.push_str(&s);
        }
    }
    Ok((status.code(), text))
}

fn print_rule(rule: &Rule, ui: &Ui) {
    println!();
    println!("  {} {}", ui.accent_bold("诊断"), ui.bold(&rule.title));
    for c in &rule.causes {
        println!("    {} {}", ui.dim("·"), c);
    }
    if !rule.fixes.is_empty() {
        println!("    {}", ui.dim("可以试："));
        for f in &rule.fixes {
            println!("      {} {}", ui.accent("$"), f);
        }
    }
}

/// 自动安装缺的工具：优先用本机可用的包管理器（winget/brew/apt/pacman/pip…），
/// 实在没有配方时回退到 errors.toml 里登记的 winget id。
pub fn install_tool(tool: &str, rules: &Rules, root: &Path, ui: &Ui) -> bool {
    if crate::pkg::plan(tool).is_some() {
        return crate::pkg::install(tool, root, ui);
    }
    let Some(id) = winget_id(rules, tool) else {
        println!("    {}", ui.dim("这个工具没有登记自动安装方式，请手动安装"));
        for line in crate::pkg::manual_hint(tool) {
            println!("      {} {}", ui.dim("·"), ui.dim(&line));
        }
        return false;
    };
    if !which("winget") {
        println!("    {}", ui.dim("本机没有 winget，无法自动安装"));
        return false;
    }
    println!();
    println!(
        "  {} {} {}",
        ui.accent("↻"),
        ui.bold(&format!("自动安装 {tool}")),
        ui.dim(&format!("winget install {id}"))
    );
    let cmd = format!(
        "winget install --id {id} -e --silent --accept-source-agreements --accept-package-agreements"
    );
    match run_streaming(root, &cmd) {
        Ok(_) => {
            if which(tool) {
                println!("  {}", ui.ok("安装完成，继续执行"));
                true
            } else {
                println!(
                    "  {}",
                    ui.warn(
                        "安装命令已结束，但当前终端还认不到它：重开终端（刷新 PATH）后再跑一次"
                    )
                );
                false
            }
        }
        Err(e) => {
            println!("  {}", ui.err(&format!("winget 启动失败：{e}")));
            false
        }
    }
}

/// 按顺序执行步骤；返回执行统计（不 panic，失败写进 Outcome）
pub fn execute(root: &Path, notes: &[String], opts: &Options, ui: &Ui) -> Result<Outcome> {
    let started = Instant::now();
    let mut out = Outcome::default();
    let rules = load_rules();

    let steps: Vec<Step> = notes.iter().filter_map(|n| Step::parse(n)).collect();
    if steps.is_empty() {
        return Ok(out);
    }

    let mut cache: HashMap<String, bool> = HashMap::new();
    let mut dead: Vec<String> = Vec::new();

    for step in steps {
        match step.phase {
            Phase::Navigate => {
                out.skipped += 1;
                continue;
            }
            Phase::Dev if !opts.include_dev => {
                out.skipped += 1;
                println!(
                    "  {} {} {}",
                    ui.dim("跳过"),
                    step.command,
                    ui.dim("（长驻进程，加 --run-all 才执行）")
                );
                continue;
            }
            Phase::Other if !opts.include_other => {
                out.skipped += 1;
                continue;
            }
            _ => {}
        }

        if let Some(tool) = step.tool.as_deref() {
            if dead.iter().any(|t| t == tool) {
                out.skipped += 1;
                continue;
            }
            let mut ok = *cache.entry(tool.to_string()).or_insert_with(|| which(tool));
            if !ok && opts.auto_fix {
                ok = install_tool(tool, &rules, root, ui);
                cache.insert(tool.to_string(), ok);
            }
            if !ok {
                out.blocked += 1;
                println!(
                    "  {}  {}",
                    ui.err(&step.command),
                    ui.dim(&format!("无法执行：找不到 {tool}"))
                );
                println!("     {}", ui.dim(install_hint(tool)));
                if !opts.auto_fix {
                    println!("     {}", ui.dim("加 --auto-fix 可尝试自动安装"));
                }
                out.errors
                    .push(format!("缺少 {tool}，未执行：{}", step.command));
                dead.push(tool.to_string());
                continue;
            }
        }

        println!();
        println!(
            "  {} {} {}",
            ui.accent("▶"),
            ui.bold(&step.command),
            ui.dim("…")
        );
        let tick = Instant::now();

        let (code, text) = match run_streaming(root, &step.command) {
            Ok(v) => v,
            Err(e) => {
                out.failed += 1;
                out.errors.push(format!("{} 无法启动：{e}", step.command));
                println!(
                    "  {}  {}",
                    ui.err(&format!("{} 无法启动", step.command)),
                    ui.dim(&e.to_string())
                );
                break;
            }
        };

        if code == Some(0) {
            out.ran += 1;
            println!(
                "  {}  {}",
                ui.ok(&step.command),
                ui.dim(&format!("{:.1}s", tick.elapsed().as_secs_f64()))
            );
            continue;
        }

        let code_s = code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".into());
        println!();
        println!(
            "  {}  {}",
            ui.err(&format!("{} 失败", step.command)),
            ui.dim(&format!("exit {code_s}"))
        );

        // 查诊断库
        let rule = rules.rules.iter().find(|r| r.matches(&text)).cloned();
        if let Some(r) = &rule {
            print_rule(r, ui);
        } else {
            println!(
                "    {}",
                ui.dim(
                    "没匹配到已知错误；常见原因：网络 / 代理 / 包管理器未初始化 / SDK 版本不匹配"
                )
            );
        }
        println!(
            "    {} cd {} && {}",
            ui.dim("手动排查："),
            root.display(),
            step.command
        );

        // 自动修复 + 重试一次
        let mut healed = false;
        if opts.auto_fix {
            if let Some(r) = &rule {
                if let Some(fix) = r.fixes.first() {
                    println!();
                    println!(
                        "  {} {}",
                        ui.accent("↻"),
                        ui.bold(&format!("尝试修复：{fix}"))
                    );
                    let _ = run_streaming(root, fix);
                    println!(
                        "  {} {}",
                        ui.accent("↻"),
                        ui.bold(&format!("重试：{}", step.command))
                    );
                    match run_streaming(root, &step.command) {
                        Ok((Some(0), _)) => {
                            out.fixed += 1;
                            out.ran += 1;
                            healed = true;
                            println!("  {}", ui.ok("修复后成功"));
                        }
                        Ok((c, _)) => {
                            println!(
                                "  {}",
                                ui.err(&format!("仍然失败（exit {}）", c.unwrap_or(-1)))
                            );
                        }
                        Err(e) => println!("  {}", ui.err(&format!("重试无法启动：{e}"))),
                    }
                }
            }
        }

        if healed {
            continue;
        }

        out.failed += 1;
        out.errors.push(format!("{} 退出码 {code_s}", step.command));
        if let Some(r) = &opts.retry {
            println!("    {} {}", ui.dim("修复后重跑："), r);
        }
        println!("    {}", ui.dim("后续步骤依赖它，已停止执行"));
        break;
    }

    out.elapsed_ms = started.elapsed().as_millis();
    Ok(out)
}

/// 打印执行结果小结
pub fn print_summary(out: &Outcome, root: &Path, ui: &Ui) {
    println!();
    if out.has_problem() {
        let mut parts = Vec::new();
        if out.ran > 0 {
            parts.push(format!("{} 步完成", out.ran));
        }
        if out.fixed > 0 {
            parts.push(format!("{} 步自愈", out.fixed));
        }
        if out.blocked > 0 {
            parts.push(format!("{} 步受阻", out.blocked));
        }
        if out.failed > 0 {
            parts.push(format!("{} 步失败", out.failed));
        }
        println!(
            "  {}  {}",
            ui.warn(&parts.join("，")),
            ui.dim(&format!("用时 {:.1}s", out.elapsed_ms as f64 / 1000.0))
        );
        for e in out.errors.iter().take(3) {
            println!("    {} {}", ui.dim("·"), e);
        }
        println!(
            "    {} cd {}",
            ui.dim("工程已经生成好了，补齐上面缺的东西后手动执行："),
            root.display()
        );
    } else if out.ran == 0 && out.skipped > 0 {
        println!(
            "  {}  {}",
            ui.warn(&format!("已跳过 {} 步", out.skipped)),
            ui.dim("长驻进程和构建命令要加 --run-all 才会执行")
        );
    } else {
        println!(
            "  {}  {}",
            ui.ok(&format!("后续步骤全部完成（{} 步）", out.ran)),
            ui.dim(&format!("用时 {:.1}s", out.elapsed_ms as f64 / 1000.0))
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_steps() {
        assert_eq!(Step::parse("cd my-app").unwrap().phase, Phase::Navigate);
        assert_eq!(Step::parse("npm install").unwrap().phase, Phase::Install);
        assert_eq!(Step::parse("npm ci").unwrap().phase, Phase::Install);
        assert_eq!(Step::parse("npm run dev").unwrap().phase, Phase::Dev);
        assert_eq!(
            Step::parse("uvicorn app.main:app --reload").unwrap().phase,
            Phase::Dev
        );
        assert_eq!(
            Step::parse("cargo run --release").unwrap().phase,
            Phase::Dev
        );
        assert_eq!(Step::parse("cargo fetch").unwrap().phase, Phase::Install);
        assert_eq!(
            Step::parse("docker compose up -d").unwrap().phase,
            Phase::Dev
        );
        assert_eq!(Step::parse("pytest -q").unwrap().phase, Phase::Other);
    }

    #[test]
    fn non_commands_are_ignored() {
        assert!(Step::parse("用任意 Markdown 编辑器打开").is_none());
        assert!(Step::parse("先申请 API key，再填到 .env").is_none());
        assert!(Step::parse("").is_none());
        assert!(Step::parse("# 注释").is_none());
    }

    #[test]
    fn tool_detection() {
        let s = Step::parse("npm install").unwrap();
        assert_eq!(s.tool.as_deref(), Some("npm"));
        let s = Step::parse("./gradlew bootRun").unwrap();
        assert_eq!(s.phase, Phase::Dev);
        assert_eq!(s.tool.as_deref(), Some("gradlew"));
        let s = Step::parse("python3 -m venv .venv").unwrap();
        assert_eq!(s.tool.as_deref(), Some("python3"));
    }

    #[test]
    fn install_hints_cover_common_tools() {
        assert!(install_hint("npm").contains("nodejs.org"));
        assert!(install_hint("cargo").contains("rustup.rs"));
        assert!(!install_hint("unknown-tool").is_empty());
    }

    #[test]
    fn rules_load_and_match() {
        let rules = load_rules();
        assert!(rules.rules.len() >= 10, "内置诊断规则应不少于 10 条");
        assert!(rules.winget.contains_key("node"));

        let npm404 = rules
            .rules
            .iter()
            .find(|r| r.id == "npm-404")
            .expect("应有 npm-404 规则");
        assert!(npm404.matches("npm error 404 Not Found - GET https://registry/xxx"));
        assert!(!npm404.matches("everything is fine"));
    }

    #[test]
    fn foreign_language_tools_are_recognized() {
        assert_eq!(
            Step::parse("gfortran -c main.f90").unwrap().phase,
            Phase::Other
        );
        assert_eq!(Step::parse("cobc -x main.cob").unwrap().phase, Phase::Other);
        assert_eq!(Step::parse("mix deps.get").unwrap().phase, Phase::Install);
    }
}
