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
            Manager::Apt
                | Manager::Dnf
                | Manager::Pacman
                | Manager::Yay
                | Manager::Paru
                | Manager::Zypper
                | Manager::Apk
        )
    }

    /// 生成完整安装命令
    pub fn command(self, pkg: &str) -> String {
        let sudo = if self.root() && !is_root() {
            "sudo "
        } else {
            ""
        };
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
        std::env::var("EUID").map(|v| v == "0").unwrap_or(false)
            || std::env::var("USER").map(|u| u == "root").unwrap_or(false)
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
    list.iter()
        .map(|m| m.name())
        .collect::<Vec<_>>()
        .join(" / ")
}

/// 工具 → 包名：统一查 `dependencies.toml`（见 `deps` 模块）
fn lookup(tool: &str, mgr: Manager) -> Option<String> {
    crate::deps::package(tool, mgr.name()).map(|s| s.to_string())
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
    if out.is_empty() {
        if let Some(dep) = crate::deps::get(tool) {
            if !dep.manual.is_empty() {
                out.push(dep.manual.clone());
            }
            if !dep.url.is_empty() {
                out.push(format!("官网: {}", dep.url));
            }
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
        crate::deps::get(t).is_some()
    }

    #[test]
    fn command_shapes() {
        assert!(Manager::Winget
            .command("X.Y")
            .contains("winget install --id X.Y"));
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
