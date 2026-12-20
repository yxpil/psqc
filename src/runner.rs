//! 生成后自动执行「下一步」：装依赖、起服务，并在遇到阻碍时说明原因。
//!
//! 设计原则：
//! - 只跑**能明确识别**的命令（首词是已知工具），中文说明、注释一律跳过；
//! - 默认只跑安装类步骤；长驻进程（`npm run dev`、`cargo run`）需要显式 `--run-all`；
//! - 缺工具时**不硬跑**，直接给出安装方式并标记为受阻；
//! - 一步失败立刻停下，因为后面的步骤通常依赖它。

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::Result;

use crate::ui::Ui;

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
    /// 失败提示里给出的重试入口
    pub retry: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub ran: usize,
    pub failed: usize,
    pub blocked: usize,
    pub skipped: usize,
    pub elapsed_ms: u128,
    pub errors: Vec<String>,
}

impl Outcome {
    pub fn has_problem(&self) -> bool {
        self.failed > 0 || self.blocked > 0
    }
}

/// 认得出来的命令首词（其余的一律当说明文字，不执行）
const TOOLS: &[&str] = &[
    "node", "npm", "npx", "pnpm", "yarn", "bun", "deno", "python", "python3", "py", "pip", "pip3",
    "uv", "poetry", "pipenv", "conda", "mamba", "cargo", "rustup", "go", "java", "javac", "mvn",
    "mvnw", "gradle", "gradlew", "composer", "php", "ruby", "bundle", "gem", "pod", "dotnet",
    "flutter", "dart", "swift", "swiftc", "xcodebuild", "cmake", "make", "ninja", "gcc", "g++",
    "clang", "meson", "bazel", "docker", "docker-compose", "kubectl", "terraform", "tofu", "helm",
    "ansible", "pio", "platformio", "arduino-cli", "godot", "love", "zig", "nim", "nimble", "git",
    "hugo", "jekyll", "mkdocs", "sphinx-build", "jupyter", "streamlit", "uvicorn", "gunicorn",
    "flask", "scrapy", "pytest", "vitest", "jest", "tsc", "vite", "next", "nuxt", "astro", "ng",
    "remix", "expo", "eas", "tar", "unzip", "curl", "wget", "psqc",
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
        if !looks_like_script && !TOOLS.contains(&tool.as_str()) {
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

fn which(tool: &str) -> bool {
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
        "go" => "安装 Go：https://go.dev/dl/",
        "java" | "javac" | "mvn" | "mvnw" | "gradle" | "gradlew" => {
            "安装 JDK 17+ 与 Maven / Gradle：https://adoptium.net"
        }
        "composer" | "php" => "安装 PHP + Composer：https://getcomposer.org",
        "ruby" | "bundle" | "gem" | "pod" => "安装 Ruby：https://rubyinstaller.org",
        "dotnet" => "安装 .NET SDK：https://dot.net",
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
        "zig" => "安装 Zig：https://ziglang.org/download/",
        "nim" | "nimble" => "安装 Nim：https://nim-lang.org/install.html",
        _ => "请先安装该工具，再重跑本步骤",
    }
}

fn shell(command: &str) -> Command {
    #[cfg(windows)]
    {
        // /D 关掉 AutoRun，避免用户注册表里的 autorun 干扰输出
        let mut c = Command::new("cmd");
        c.arg("/D").arg("/C").arg(command);
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("sh");
        c.arg("-c").arg(command);
        c
    }
}

/// 按顺序执行步骤；返回执行统计（不 panic，失败写进 Outcome）
pub fn execute(root: &Path, notes: &[String], opts: &Options, ui: &Ui) -> Result<Outcome> {
    let started = Instant::now();
    let mut out = Outcome::default();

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
            let ok = *cache.entry(tool.to_string()).or_insert_with(|| which(tool));
            if !ok {
                out.blocked += 1;
                println!(
                    "  {}  {}",
                    ui.err(&step.command),
                    ui.dim(&format!("无法执行：找不到 {tool}"))
                );
                println!("     {}", ui.dim(install_hint(tool)));
                out.errors.push(format!("缺少 {tool}，未执行：{}", step.command));
                dead.push(tool.to_string());
                continue;
            }
            if dead.iter().any(|t| t == tool) {
                out.skipped += 1;
                continue;
            }
        }

        println!();
        println!("  {} {} {}", ui.accent("▶"), ui.bold(&step.command), ui.dim("…"));
        let tick = Instant::now();

        let status = shell(&step.command)
            .current_dir(root)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status();

        match status {
            Ok(s) if s.success() => {
                out.ran += 1;
                println!(
                    "  {}  {}",
                    ui.ok(&step.command),
                    ui.dim(&format!("{:.1}s", tick.elapsed().as_secs_f64()))
                );
            }
            Ok(s) => {
                let code = s.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into());
                out.failed += 1;
                out.errors.push(format!("{} 退出码 {code}", step.command));
                println!();
                println!(
                    "  {}  {}",
                    ui.err(&format!("{} 失败", step.command)),
                    ui.dim(&format!("exit {code}"))
                );
                println!(
                    "    {}",
                    ui.dim("常见原因：网络 / 代理 / 包管理器未初始化 / SDK 版本不匹配 / 权限不足")
                );
                println!("    {} cd {} && {}", ui.dim("排查："), root.display(), step.command);
                if let Some(r) = &opts.retry {
                    println!("    {} {}", ui.dim("修复后重跑："), r);
                }
                println!("    {}", ui.dim("后续步骤依赖它，已停止执行"));
                break;
            }
            Err(e) => {
                out.failed += 1;
                out.errors.push(format!("{} 无法启动：{e}", step.command));
                println!("  {}  {}", ui.err(&format!("{} 无法启动", step.command)), ui.dim(&e.to_string()));
                break;
            }
        }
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
        assert_eq!(Step::parse("uvicorn app.main:app --reload").unwrap().phase, Phase::Dev);
        assert_eq!(Step::parse("cargo run --release").unwrap().phase, Phase::Dev);
        assert_eq!(Step::parse("cargo fetch").unwrap().phase, Phase::Install);
        assert_eq!(Step::parse("docker compose up -d").unwrap().phase, Phase::Dev);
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
}
