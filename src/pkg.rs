//! 跨平台包管理器适配层
//!
//! psqc 在缺工具时不再写死 winget，而是按当前系统挑一个「已经装好」的包管理器：
//!
//! * Windows：winget → choco → scoop
//! * macOS  ：brew
//! * Linux  ：yay / paru（AUR）→ pacman → apt → dnf → zypper → apk
//! * 兜底   ：pip / cargo / npm（工具本身发布在这些生态里时）
//!
//! 每个工具只需要在表里登记各包管理器下的包名，命令、权限提升、参数细节都由这里统一拼。

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use crate::runner;
use crate::ui::Ui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // 变体按平台条件使用：Windows 构建用不到 Linux 的包管理器
pub enum Manager {
    Winget,
    Choco,
    Scoop,
    Brew,
    Apt,
    Dnf,
    Pacman,
    Yay,
    Paru,
    Zypper,
    Apk,
    Pip,
    Cargo,
    Npm,
}

impl Manager {
    pub fn name(self) -> &'static str {
        match self {
            Manager::Winget => "winget",
            Manager::Choco => "choco",
            Manager::Scoop => "scoop",
            Manager::Brew => "brew",
            Manager::Apt => "apt",
            Manager::Dnf => "dnf",
            Manager::Pacman => "pacman",
            Manager::Yay => "yay",
            Manager::Paru => "paru",
            Manager::Zypper => "zypper",
            Manager::Apk => "apk",
            Manager::Pip => "pip",
            Manager::Cargo => "cargo",
            Manager::Npm => "npm",
        }
    }

    fn probe(self) -> &'static str {
        self.name()
    }

    /// 是否需要在命令里加 sudo（Linux 系统包管理器）
    fn root(self) -> bool {
        matches!(
            self,
            Manager::Apt | Manager::Dnf | Manager::Pacman | Manager::Yay | Manager::Paru | Manager::Zypper | Manager::Apk
        )
    }

    /// 生成完整安装命令
    pub fn command(self, pkg: &str) -> String {
        let sudo = if self.root() && !is_root() { "sudo " } else { "" };
        match self {
            Manager::Winget => format!(
                "winget install --id {pkg} -e --silent --accept-source-agreements --accept-package-agreements"
            ),
            Manager::Choco => format!("choco install {pkg} -y --no-progress"),
            Manager::Scoop => format!("scoop install {pkg}"),
            Manager::Brew => match pkg.strip_prefix("cask:") {
                Some(c) => format!("brew install --cask {c}"),
                None => format!("brew install {pkg}"),
            },
            Manager::Apt => format!("{sudo}apt-get install -y {pkg}"),
            Manager::Dnf => format!("{sudo}dnf install -y {pkg}"),
            Manager::Pacman => format!("{sudo}pacman -S --noconfirm --needed {pkg}"),
            Manager::Yay => format!("{sudo}yay -S --noconfirm --needed {pkg}"),
            Manager::Paru => format!("{sudo}paru -S --noconfirm --needed {pkg}"),
            Manager::Zypper => format!("{sudo}zypper --non-interactive install {pkg}"),
            Manager::Apk => format!("{sudo}apk add {pkg}"),
            Manager::Pip => format!("{} -m pip install --upgrade {}", python(), pkg),
            Manager::Cargo => format!("cargo install {pkg}"),
            Manager::Npm => format!("npm install -g {pkg}"),
        }
    }
}

fn python() -> &'static str {
    if cfg!(windows) {
        "python"
    } else {
        "python3"
    }
}

fn is_root() -> bool {
    #[cfg(unix)]
    {
        // 不去调外部 id：geteuid 需要 libc，这里用 UID 环境近似
        std::env::var("EUID").map(|v| v == "0").unwrap_or(false) || std::env::var("USER") .map(|u| u == "root").unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// 当前系统推荐的包管理器顺序
fn preference() -> &'static [Manager] {
    #[cfg(windows)]
    {
        &[
            Manager::Winget,
            Manager::Choco,
            Manager::Scoop,
            Manager::Pip,
            Manager::Cargo,
            Manager::Npm,
        ]
    }
    #[cfg(target_os = "macos")]
    {
        &[Manager::Brew, Manager::Pip, Manager::Cargo, Manager::Npm]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        &[
            Manager::Yay,
            Manager::Paru,
            Manager::Pacman,
            Manager::Apt,
            Manager::Dnf,
            Manager::Zypper,
            Manager::Apk,
            Manager::Pip,
            Manager::Cargo,
            Manager::Npm,
        ]
    }
}

fn has(cmd: &str) -> bool {
    #[cfg(windows)]
    {
        Command::new("where")
            .arg(cmd)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        Command::new("sh")
            .arg("-c")
            .arg(format!("command -v {cmd}"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

/// 本机可用包管理器（按优先级）
pub fn detect() -> Vec<Manager> {
    static CACHE: OnceLock<Vec<Manager>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            preference()
                .iter()
                .copied()
                .filter(|m| has(m.probe()))
                .collect()
        })
        .clone()
}

/// 给 doctor / 报错提示用的一句人话
pub fn describe_managers() -> String {
    let list = detect();
    if list.is_empty() {
        return "没有检测到包管理器".to_string();
    }
    list.iter().map(|m| m.name()).collect::<Vec<_>>().join(" / ")
}

/// 工具 → 包名映射表
struct Row {
    tool: &'static str,
    winget: &'static str,
    choco: &'static str,
    scoop: &'static str,
    brew: &'static str,
    apt: &'static str,
    dnf: &'static str,
    pacman: &'static str,
    apk: &'static str,
}

const ROWS: &[Row] = &[
    // ---- 基础运行时 ----
    Row { tool: "node", winget: "OpenJS.NodeJS.LTS", choco: "nodejs-lts", scoop: "nodejs-lts", brew: "node", apt: "nodejs", dnf: "nodejs", pacman: "nodejs", apk: "nodejs" },
    Row { tool: "npm", winget: "OpenJS.NodeJS.LTS", choco: "nodejs-lts", scoop: "nodejs-lts", brew: "node", apt: "npm", dnf: "npm", pacman: "npm", apk: "npm" },
    Row { tool: "npx", winget: "OpenJS.NodeJS.LTS", choco: "nodejs-lts", scoop: "nodejs-lts", brew: "node", apt: "npm", dnf: "npm", pacman: "npm", apk: "npm" },
    Row { tool: "pnpm", winget: "pnpm.pnpm", choco: "pnpm", scoop: "pnpm", brew: "pnpm", apt: "", dnf: "", pacman: "pnpm", apk: "" },
    Row { tool: "yarn", winget: "Yarn.Yarn", choco: "yarn", scoop: "yarn", brew: "yarn", apt: "yarnpkg", dnf: "", pacman: "yarn", apk: "" },
    Row { tool: "bun", winget: "Oven-sh.Bun", choco: "", scoop: "bun", brew: "oven-sh/bun/bun", apt: "", dnf: "", pacman: "bun-bin", apk: "" },
    Row { tool: "deno", winget: "DenoLand.Deno", choco: "deno", scoop: "deno", brew: "deno", apt: "", dnf: "", pacman: "deno", apk: "" },
    Row { tool: "python", winget: "Python.Python.3.12", choco: "python", scoop: "python", brew: "python@3.12", apt: "python3", dnf: "python3", pacman: "python", apk: "python3" },
    Row { tool: "python3", winget: "Python.Python.3.12", choco: "python", scoop: "python", brew: "python@3.12", apt: "python3", dnf: "python3", pacman: "python", apk: "python3" },
    Row { tool: "py", winget: "Python.Python.3.12", choco: "python", scoop: "python", brew: "python@3.12", apt: "python3", dnf: "python3", pacman: "python", apk: "python3" },
    Row { tool: "pip", winget: "Python.Python.3.12", choco: "python", scoop: "python", brew: "python@3.12", apt: "python3-pip", dnf: "python3-pip", pacman: "python-pip", apk: "py3-pip" },
    Row { tool: "pip3", winget: "Python.Python.3.12", choco: "python", scoop: "python", brew: "python@3.12", apt: "python3-pip", dnf: "python3-pip", pacman: "python-pip", apk: "py3-pip" },
    Row { tool: "cargo", winget: "Rustlang.Rustup", choco: "rustup.install", scoop: "rustup", brew: "rustup", apt: "cargo", dnf: "cargo", pacman: "rustup", apk: "cargo" },
    Row { tool: "rustc", winget: "Rustlang.Rustup", choco: "rustup.install", scoop: "rustup", brew: "rustup", apt: "rustc", dnf: "rust", pacman: "rustup", apk: "rust" },
    Row { tool: "rustup", winget: "Rustlang.Rustup", choco: "rustup.install", scoop: "rustup", brew: "rustup", apt: "rustup", dnf: "rustup", pacman: "rustup", apk: "rustup" },
    Row { tool: "go", winget: "GoLang.Go", choco: "golang", scoop: "go", brew: "go", apt: "golang-go", dnf: "golang", pacman: "go", apk: "go" },
    Row { tool: "java", winget: "EclipseAdoptium.Temurin.21.JDK", choco: "temurin21", scoop: "temurin21-jdk", brew: "temurin", apt: "openjdk-21-jdk", dnf: "java-21-openjdk-devel", pacman: "jdk-openjdk", apk: "openjdk21" },
    Row { tool: "mvn", winget: "Apache.Maven", choco: "maven", scoop: "maven", brew: "maven", apt: "maven", dnf: "maven", pacman: "maven", apk: "maven" },
    Row { tool: "gradle", winget: "Gradle.Gradle", choco: "gradle", scoop: "gradle", brew: "gradle", apt: "gradle", dnf: "gradle", pacman: "gradle", apk: "" },
    Row { tool: "dotnet", winget: "Microsoft.DotNet.SDK.8", choco: "dotnet-sdk", scoop: "dotnet-sdk", brew: "dotnet", apt: "dotnet-sdk-8.0", dnf: "dotnet-sdk-8.0", pacman: "dotnet-sdk", apk: "dotnet8-sdk" },
    Row { tool: "php", winget: "PHP.PHP", choco: "php", scoop: "php", brew: "php", apt: "php", dnf: "php", pacman: "php", apk: "php83" },
    Row { tool: "composer", winget: "Composer.Composer", choco: "composer", scoop: "composer", brew: "composer", apt: "composer", dnf: "composer", pacman: "composer", apk: "" },
    Row { tool: "ruby", winget: "RubyInstallerTeam.Ruby.3.3", choco: "ruby", scoop: "ruby", brew: "ruby", apt: "ruby-full", dnf: "ruby", pacman: "ruby", apk: "ruby" },
    Row { tool: "git", winget: "Git.Git", choco: "git", scoop: "git", brew: "git", apt: "git", dnf: "git", pacman: "git", apk: "git" },
    Row { tool: "gh", winget: "GitHub.cli", choco: "gh", scoop: "gh", brew: "gh", apt: "gh", dnf: "gh", pacman: "github-cli", apk: "github-cli" },
    // ---- 构建 / 运维 ----
    Row { tool: "cmake", winget: "Kitware.CMake", choco: "cmake", scoop: "cmake", brew: "cmake", apt: "cmake", dnf: "cmake", pacman: "cmake", apk: "cmake" },
    Row { tool: "ninja", winget: "Ninja-build.Ninja", choco: "ninja", scoop: "ninja", brew: "ninja", apt: "ninja-build", dnf: "ninja-build", pacman: "ninja", apk: "ninja" },
    Row { tool: "make", winget: "GnuWin32.Make", choco: "make", scoop: "make", brew: "make", apt: "build-essential", dnf: "make", pacman: "make", apk: "make" },
    Row { tool: "docker", winget: "Docker.DockerDesktop", choco: "docker-desktop", scoop: "", brew: "cask:docker", apt: "docker.io", dnf: "docker", pacman: "docker", apk: "docker" },
    Row { tool: "kubectl", winget: "Kubernetes.kubectl", choco: "kubernetes-cli", scoop: "kubectl", brew: "kubernetes-cli", apt: "", dnf: "", pacman: "kubectl", apk: "kubectl" },
    Row { tool: "helm", winget: "Helm.Helm", choco: "kubernetes-helm", scoop: "helm", brew: "helm", apt: "", dnf: "", pacman: "helm", apk: "helm" },
    Row { tool: "terraform", winget: "Hashicorp.Terraform", choco: "terraform", scoop: "terraform", brew: "terraform", apt: "", dnf: "terraform", pacman: "terraform", apk: "terraform" },
    Row { tool: "zig", winget: "zig.zig", choco: "zig", scoop: "zig", brew: "zig", apt: "", dnf: "", pacman: "zig", apk: "zig" },
    Row { tool: "godot", winget: "GodotEngine.GodotEngine", choco: "godot", scoop: "godot", brew: "cask:godot", apt: "", dnf: "", pacman: "godot", apk: "" },
    Row { tool: "flutter", winget: "Google.Flutter", choco: "", scoop: "flutter", brew: "cask:flutter", apt: "", dnf: "", pacman: "flutter", apk: "" },
    Row { tool: "dart", winget: "Google.DartSDK", choco: "dart-sdk", scoop: "dart", brew: "dart", apt: "", dnf: "", pacman: "dart", apk: "" },
    // ---- 偏门语言 ----
    Row { tool: "lua", winget: "DEVCOM.Lua", choco: "lua", scoop: "lua", brew: "lua", apt: "lua5.4", dnf: "lua", pacman: "lua", apk: "lua5.4" },
    Row { tool: "perl", winget: "StrawberryPerl.StrawberryPerl", choco: "strawberryperl", scoop: "perl", brew: "perl", apt: "perl", dnf: "perl", pacman: "perl", apk: "perl" },
    Row { tool: "r", winget: "RProject.R", choco: "r.project", scoop: "r", brew: "r", apt: "r-base", dnf: "R", pacman: "r", apk: "R" },
    Row { tool: "julia", winget: "JulienNeuhart.Julia", choco: "julia", scoop: "julia", brew: "julia", apt: "julia", dnf: "julia", pacman: "julia", apk: "julia" },
    Row { tool: "erl", winget: "Erlang.ErlangOTP", choco: "erlang", scoop: "erlang", brew: "erlang", apt: "erlang", dnf: "erlang", pacman: "erlang", apk: "erlang" },
    Row { tool: "erlc", winget: "Erlang.ErlangOTP", choco: "erlang", scoop: "erlang", brew: "erlang", apt: "erlang", dnf: "erlang", pacman: "erlang", apk: "erlang" },
    Row { tool: "elixir", winget: "Elixir.Elixir", choco: "elixir", scoop: "elixir", brew: "elixir", apt: "elixir", dnf: "elixir", pacman: "elixir", apk: "elixir" },
    Row { tool: "mix", winget: "Elixir.Elixir", choco: "elixir", scoop: "elixir", brew: "elixir", apt: "elixir", dnf: "elixir", pacman: "elixir", apk: "elixir" },
    Row { tool: "ghc", winget: "Well-Typed.Cabal", choco: "", scoop: "ghc", brew: "ghc", apt: "ghc", dnf: "ghc", pacman: "ghc", apk: "ghc" },
    Row { tool: "cabal", winget: "Well-Typed.Cabal", choco: "", scoop: "cabal", brew: "cabal-install", apt: "cabal-install", dnf: "cabal-install", pacman: "cabal-install", apk: "" },
    Row { tool: "ocaml", winget: "", choco: "", scoop: "", brew: "ocaml", apt: "ocaml", dnf: "ocaml", pacman: "ocaml", apk: "ocaml" },
    Row { tool: "dune", winget: "", choco: "", scoop: "", brew: "dune", apt: "dune", dnf: "dune", pacman: "dune", apk: "" },
    Row { tool: "opam", winget: "", choco: "", scoop: "", brew: "opam", apt: "opam", dnf: "opam", pacman: "opam", apk: "opam" },
    Row { tool: "gfortran", winget: "", choco: "mingw", scoop: "gcc", brew: "gcc", apt: "gfortran", dnf: "gcc-gfortran", pacman: "gcc-fortran", apk: "gfortran" },
    Row { tool: "cobc", winget: "", choco: "", scoop: "", brew: "gnu-cobol", apt: "gnucobol", dnf: "gnucobol", pacman: "gnucobol", apk: "gnucobol" },
    Row { tool: "gnat", winget: "", choco: "", scoop: "", brew: "gnat", apt: "gnat", dnf: "gcc-gnat", pacman: "gcc-ada", apk: "gcc-gnat" },
    Row { tool: "alr", winget: "", choco: "", scoop: "", brew: "alire", apt: "", dnf: "", pacman: "alire", apk: "" },
    Row { tool: "crystal", winget: "", choco: "", scoop: "", brew: "crystal", apt: "crystal", dnf: "", pacman: "crystal", apk: "crystal" },
    Row { tool: "odin", winget: "", choco: "", scoop: "", brew: "odin", apt: "", dnf: "", pacman: "odin", apk: "" },
    Row { tool: "v", winget: "", choco: "", scoop: "", brew: "vlang", apt: "", dnf: "", pacman: "vlang", apk: "" },
    Row { tool: "dmd", winget: "", choco: "dmd", scoop: "dmd", brew: "dmd", apt: "ldc", dnf: "ldc", pacman: "dmd", apk: "ldc" },
    Row { tool: "scala", winget: "", choco: "scala", scoop: "scala", brew: "scala", apt: "scala", dnf: "scala", pacman: "scala", apk: "scala" },
    Row { tool: "sbt", winget: "", choco: "sbt", scoop: "sbt", brew: "sbt", apt: "", dnf: "", pacman: "sbt", apk: "" },
    Row { tool: "groovy", winget: "", choco: "groovy", scoop: "groovy", brew: "groovy", apt: "groovy", dnf: "groovy", pacman: "groovy", apk: "groovy" },
    Row { tool: "racket", winget: "Racket.Racket", choco: "racket", scoop: "racket", brew: "racket", apt: "racket", dnf: "racket", pacman: "racket", apk: "racket" },
    Row { tool: "tclsh", winget: "", choco: "", scoop: "", brew: "tcl-tk", apt: "tcl", dnf: "tcl", pacman: "tcl", apk: "tcl" },
    Row { tool: "swipl", winget: "SWI-Prolog.SWI-Prolog", choco: "swi-prolog", scoop: "swipl", brew: "swi-prolog", apt: "swi-prolog", dnf: "pl", pacman: "swi-prolog", apk: "swi-prolog" },
    Row { tool: "nasm", winget: "NASM.NASM", choco: "nasm", scoop: "nasm", brew: "nasm", apt: "nasm", dnf: "nasm", pacman: "nasm", apk: "nasm" },
    Row { tool: "vala", winget: "", choco: "", scoop: "", brew: "vala", apt: "vala", dnf: "vala", pacman: "vala", apk: "vala" },
    Row { tool: "pwsh", winget: "Microsoft.PowerShell", choco: "powershell-core", scoop: "pwsh", brew: "cask:powershell", apt: "", dnf: "", pacman: "powershell-bin", apk: "" },
];

/// 只有特定生态才有的工具（pip / cargo / npm 全局包）
const PIP_TOOLS: &[(&str, &str)] = &[
    ("uv", "uv"),
    ("poetry", "poetry"),
    ("pipenv", "pipenv"),
    ("platformio", "platformio"),
    ("pio", "platformio"),
    ("meson", "meson"),
    ("scons", "scons"),
    ("twine", "twine"),
    ("black", "black"),
    ("ruff", "ruff"),
];

const CARGO_TOOLS: &[(&str, &str)] = &[("tokei", "tokei"), ("cargo-edit", "cargo-edit"), ("cargo-watch", "cargo-watch")];

const NPM_TOOLS: &[(&str, &str)] = &[
    ("typescript", "typescript"),
    ("tsc", "typescript"),
    ("solc", "solc"),
    ("serve", "serve"),
    ("nodemon", "nodemon"),
];

fn lookup(tool: &str, mgr: Manager) -> Option<String> {
    match mgr {
        Manager::Pip => PIP_TOOLS
            .iter()
            .find(|(t, _)| *t == tool)
            .map(|(_, p)| (*p).to_string()),
        Manager::Cargo => CARGO_TOOLS
            .iter()
            .find(|(t, _)| *t == tool)
            .map(|(_, p)| (*p).to_string()),
        Manager::Npm => NPM_TOOLS
            .iter()
            .find(|(t, _)| *t == tool)
            .map(|(_, p)| (*p).to_string()),
        _ => ROWS.iter().find(|r| r.tool == tool).and_then(|r| {
            let raw = match mgr {
                Manager::Winget => r.winget,
                Manager::Choco => r.choco,
                Manager::Scoop => r.scoop,
                Manager::Brew => r.brew,
                Manager::Apt => r.apt,
                Manager::Dnf => r.dnf,
                Manager::Pacman | Manager::Yay | Manager::Paru => r.pacman,
                Manager::Zypper => r.dnf,
                Manager::Apk => r.apk,
                Manager::Pip | Manager::Cargo | Manager::Npm => unreachable!(),
            };
            if raw.is_empty() {
                None
            } else {
                Some(raw.to_string())
            }
        }),
    }
}

/// 为工具挑选：可用管理器 + 包名
pub fn plan(tool: &str) -> Option<(Manager, String)> {
    for m in detect() {
        if let Some(pkg) = lookup(tool, m) {
            return Some((m, pkg));
        }
    }
    None
}

/// 所有平台上的安装方式（给 `psqc doctor --fix` 失败提示 / info 用）
pub fn manual_hint(tool: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (label, mgr) in [
        ("Windows", Manager::Winget),
        ("macOS", Manager::Brew),
        ("Debian/Ubuntu", Manager::Apt),
        ("Fedora", Manager::Dnf),
        ("Arch", Manager::Pacman),
    ] {
        if let Some(pkg) = lookup(tool, mgr) {
            out.push(format!("{label}: {}", mgr.command(&pkg)));
        }
    }
    out
}

/// 用本机包管理器装一个工具；成功（命令 0 退出且能在 PATH 里找到）返回 true
pub fn install(tool: &str, root: &Path, ui: &Ui) -> bool {
    let Some((mgr, pkg)) = plan(tool) else {
        println!(
            "    {}",
            ui.dim(&format!(
                "没有 {} 的自动安装配方（本机可用：{}）",
                tool,
                describe_managers()
            ))
        );
        for line in manual_hint(tool) {
            println!("      {} {}", ui.dim("·"), ui.dim(&line));
        }
        return false;
    };

    let cmd = mgr.command(&pkg);
    println!();
    println!(
        "  {} {}  {}",
        ui.accent("↻"),
        ui.bold(&format!("自动安装 {tool}")),
        ui.dim(&format!("{} · {cmd}", mgr.name()))
    );

    match runner::run_streaming(root, &cmd) {
        Ok((code, _text)) => {
            // winget 对「已安装」返回 0x8A150061，所以以探测为准
            let code = code.unwrap_or(-1);
            if runner::which(tool) {
                println!("  {}", ui.ok("安装完成，继续执行"));
                return true;
            }
            println!(
                "  {}",
                ui.warn("安装命令已结束，但当前终端还认不到它：重开终端（刷新 PATH）后再跑一次")
            );
            if code != 0 {
                println!("    {}", ui.dim(&format!("退出码 {code}")));
            }
            false
        }
        Err(e) => {
            println!("  {}", ui.err(&format!("{} 启动失败：{e}", mgr.name())));
            false
        }
    }
}

/// 供 `psqc pkg <tool>` 直接调用：只装、不做别的
pub fn install_verbose(tool: &str, ui: &Ui) -> bool {
    let root = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    install(tool, &root, ui)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_tools_have_recipes() {
        for t in ["node", "python", "go", "java", "mvn", "cmake", "git"] {
            assert!(rows_contain(t), "{t} 应该有安装配方");
        }
    }

    fn rows_contain(t: &str) -> bool {
        ROWS.iter().any(|r| r.tool == t)
    }

    #[test]
    fn command_shapes() {
        assert!(Manager::Winget.command("X.Y").contains("winget install --id X.Y"));
        assert!(Manager::Brew.command("cask:foo").contains("--cask foo"));
        assert!(Manager::Apt.command("go").contains("apt-get install -y go"));
        assert!(Manager::Yay.command("go").contains("yay -S"));
    }

    #[test]
    fn plan_uses_available_manager_or_none() {
        // 不管在哪个平台，要么给出带包名的方案，要么明确 None，不能 panic
        let _ = plan("node");
        assert!(lookup("node", Manager::Winget).is_some());
        assert!(lookup("不存在的工具xyz", Manager::Winget).is_none());
    }
}
