//! 依赖目录：把「模板需要什么工具、版本建议、官网、各平台怎么装」集中在一份
//! `dependencies.toml` 里。
//!
//! * 模板只用 `requires = ["node", "npm"]` 声明依赖；
//! * `psqc info` / `psqc deps` / `psqc doctor` 从这里取说明；
//! * `pkg.rs` 也优先从这里取包名，新增工具不必再改 Rust 代码。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// 内置依赖目录（编译进二进制）
const BUILTIN: &str = include_str!("../dependencies.toml");

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Dependency {
    pub tool: String,
    #[serde(default)]
    pub name: String,
    /// 版本建议，如 ">=20"
    #[serde(default)]
    pub version: String,
    /// 用途说明
    #[serde(default)]
    pub purpose: String,
    /// 官网 / 下载页
    #[serde(default)]
    pub url: String,
    /// 手动安装补充说明
    #[serde(default)]
    pub manual: String,
    #[serde(default)]
    pub winget: String,
    #[serde(default)]
    pub choco: String,
    #[serde(default)]
    pub scoop: String,
    #[serde(default)]
    pub brew: String,
    #[serde(default)]
    pub apt: String,
    #[serde(default)]
    pub dnf: String,
    #[serde(default)]
    pub pacman: String,
    #[serde(default)]
    pub apk: String,
    #[serde(default)]
    pub pip: String,
    #[serde(default)]
    pub cargo: String,
    #[serde(default)]
    pub npm: String,
}

impl Dependency {
    /// 外部 `dependencies.toml` 覆盖内置项：只覆盖写了的字段，留空保持原值。
    fn merge_from(&mut self, other: Dependency) {
        macro_rules! take {
            ($($field:ident),* $(,)?) => {
                $(
                    if !other.$field.trim().is_empty() {
                        self.$field = other.$field;
                    }
                )*
            };
        }
        take!(
            name, version, purpose, url, manual, winget, choco, scoop, brew, apt, dnf, pacman, apk, pip,
            cargo, npm
        );
    }
}

#[derive(Debug, Deserialize)]
struct File {
    #[serde(default)]
    dependency: Vec<Dependency>,
}

pub struct Catalog {
    map: BTreeMap<String, Dependency>,
}

impl Catalog {
    fn load() -> Self {
        let parsed: File = toml::from_str(BUILTIN).expect("dependencies.toml 解析失败");
        let mut map = BTreeMap::new();
        for dep in parsed.dependency {
            insert_dep(&mut map, dep);
        }
        // exe 同目录 / 用户配置目录 / 当前目录的 dependencies.toml 可覆盖内置项。
        for path in dep_files() {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(extra) = toml::from_str::<File>(&text) else {
                continue;
            };
            for dep in extra.dependency {
                insert_dep(&mut map, dep);
            }
        }
        Self { map }
    }

    pub fn get(&self, tool: &str) -> Option<&Dependency> {
        self.map.get(&tool.trim().to_ascii_lowercase())
    }

    pub fn all(&self) -> impl Iterator<Item = &Dependency> {
        self.map.values()
    }

    /// 某个包管理器下对应的包名；yay/paru 复用 pacman，zypper 复用 dnf
    pub fn package(&self, tool: &str, manager: &str) -> Option<&str> {
        let dep = self.get(tool)?;
        let raw = match manager {
            "winget" => &dep.winget,
            "choco" => &dep.choco,
            "scoop" => &dep.scoop,
            "brew" => &dep.brew,
            "apt" => &dep.apt,
            "dnf" | "zypper" => &dep.dnf,
            "pacman" | "yay" | "paru" => &dep.pacman,
            "apk" => &dep.apk,
            "pip" => &dep.pip,
            "cargo" => &dep.cargo,
            "npm" => &dep.npm,
            _ => "",
        };
        let raw = raw.trim();
        if raw.is_empty() {
            None
        } else {
            Some(raw)
        }
    }
}

fn insert_dep(map: &mut BTreeMap<String, Dependency>, mut dep: Dependency) {
    let key = dep.tool.trim().to_ascii_lowercase();
    if key.is_empty() {
        return;
    }
    if dep.name.trim().is_empty() {
        dep.name = dep.tool.clone();
    }
    if let Some(existing) = map.get_mut(&key) {
        existing.merge_from(dep);
    } else {
        map.insert(key, dep);
    }
}

fn dep_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            out.push(parent.join("dependencies.toml"));
        }
    }
    if let Some(dir) = crate::config::config_dir() {
        out.push(dir.join("dependencies.toml"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("dependencies.toml"));
    }
    out
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(Catalog::load)
}

pub fn get(tool: &str) -> Option<&'static Dependency> {
    catalog().get(tool)
}

pub fn package(tool: &str, manager: &str) -> Option<&'static str> {
    catalog().package(tool, manager)
}

/// 人类可读的安装命令（用于 info / deps / doctor 失败提示）
pub fn install_commands(dep: &Dependency) -> Vec<String> {
    let mut out = Vec::new();
    if !dep.winget.is_empty() {
        out.push(format!("winget install --id {} -e", dep.winget));
    }
    if !dep.brew.is_empty() {
        out.push(match dep.brew.strip_prefix("cask:") {
            Some(c) => format!("brew install --cask {c}"),
            None => format!("brew install {}", dep.brew),
        });
    }
    if !dep.apt.is_empty() {
        out.push(format!("sudo apt install {}", dep.apt));
    }
    if !dep.pip.is_empty() {
        out.push(format!("pip install {}", dep.pip));
    }
    if !dep.cargo.is_empty() {
        out.push(format!("cargo install {}", dep.cargo));
    }
    if !dep.npm.is_empty() {
        out.push(format!("npm install -g {}", dep.npm));
    }
    if out.is_empty() && !dep.manual.is_empty() {
        out.push(dep.manual.clone());
    }
    out
}

/// `psqc deps` 用的一行安装摘要（最多 3 个平台）
pub fn install_summary(dep: &Dependency) -> String {
    let cmds = install_commands(dep);
    if cmds.is_empty() {
        if dep.url.is_empty() {
            "需要手动安装".to_string()
        } else {
            format!("见 {}", dep.url)
        }
    } else {
        cmds.into_iter().take(3).collect::<Vec<_>>().join("  ·  ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_core_tools() {
        for t in [
            "node", "npm", "python", "pip", "cargo", "go", "java", "mvn", "cmake", "git",
        ] {
            assert!(get(t).is_some(), "依赖目录缺少 {t}");
        }
    }

    #[test]
    fn packages_are_mapped() {
        assert_eq!(package("node", "winget"), Some("OpenJS.NodeJS.LTS"));
        assert_eq!(package("python", "apt"), Some("python3"));
        assert_eq!(package("node", "yay"), package("node", "pacman"));
    }

    #[test]
    fn install_commands_not_empty() {
        let d = get("go").unwrap();
        assert!(!install_commands(d).is_empty());
    }

    #[test]
    fn every_template_requirement_is_catalogued() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("templates");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .expect("读取 templates 目录失败")
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect();
        files.sort();
        assert!(!files.is_empty(), "templates 目录为空");

        for path in files {
            let src = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("读取 {} 失败：{e}", path.display()));
            let cfg: crate::model::Config = toml::from_str(&src)
                .unwrap_or_else(|e| panic!("{} 解析失败：{e}", path.display()));
            for t in cfg.templates {
                for tool in &t.requires {
                    assert!(
                        get(tool).is_some(),
                        "模板 {} 依赖的 {tool} 没有登记到 dependencies.toml",
                        t.id
                    );
                }
            }
        }
    }
}
