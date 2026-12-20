//! 配置加载：内置默认设置 → exe 同级模板 → 用户模板目录 → 当前目录模板
//! → 用户配置文件（同名模板覆盖）。

use crate::model::{Config, Template};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// 仓库内的基础配置（只保留默认设置，模板全部从 exe 同级 `templates/` 读取）
pub const BASE_CONFIG: &str = include_str!("../psqc.toml");

#[derive(Debug, Clone)]
pub struct Loaded {
    /// 合并后的最终配置
    pub config: Config,
    /// 实际使用的外部配置文件（没有则为 None）
    pub source: Option<PathBuf>,
    /// 外部配置文件里的原始内容（用于 `config show`）
    pub user: Option<Config>,
    /// 用户自己添加 / 覆盖的模板文件（不含发行版自带的 `templates/`）
    pub user_templates: Vec<PathBuf>,
    /// 发行版自带模板数量（exe 同级 `templates/`）
    pub builtin_count: usize,
    /// 用户扩展模板数量（配置目录 / 当前目录）
    pub custom_count: usize,
}

fn parse(src: &str, label: &str) -> Result<Config> {
    toml::from_str::<Config>(src).with_context(|| format!("解析配置失败：{label}"))
}

/// 发行版配置：和 exe 放在同一层的 `psqc.toml`，可直接编辑。
pub fn exe_config_path() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join("psqc.toml")))
}

/// 查找外部配置文件。优先级：--config > PSQC_CONFIG > 用户目录 > 当前目录
pub fn find_user_config(explicit: Option<PathBuf>) -> Result<Option<PathBuf>> {
    if let Some(p) = explicit {
        if !p.exists() {
            anyhow::bail!("指定的配置文件不存在：{}", p.display());
        }
        return Ok(Some(p));
    }
    if let Some(p) = std::env::var_os("PSQC_CONFIG") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Ok(Some(p));
        }
    }
    if let Some(dir) = config_dir() {
        let p = dir.join("psqc.toml");
        if p.exists() {
            return Ok(Some(p));
        }
    }
    let local = PathBuf::from("psqc.toml");
    if local.exists() {
        return Ok(Some(local));
    }
    Ok(None)
}

/// 用户级配置目录：Windows 用 %APPDATA%\psqc，类 Unix 用 $XDG_CONFIG_HOME/psqc
pub fn config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("psqc"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|p| p.join("psqc"))
    }
}

/// 用户模板目录（每个 .toml 是一份或多份模板）
pub fn user_template_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("PSQC_TEMPLATES_DIR") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    config_dir().map(|d| d.join("templates"))
}

/// 发行版模板目录：和 exe 放在同一层的 `templates/`。
/// 用户可以直接改这里的 TOML，不需要重新编译。
pub fn exe_template_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join("templates")))
}

/// 所有会扫描的模板目录（去重、按优先级排序）
///
/// 优先级：`PSQC_TEMPLATES_DIR`（设了就只用它）→ exe 同级 `templates/`
/// → 用户配置目录 → 当前目录。后面的目录会覆盖前面同 id 的模板。
pub fn template_dirs() -> Vec<PathBuf> {
    if let Some(p) = std::env::var_os("PSQC_TEMPLATES_DIR") {
        if !p.is_empty() {
            return vec![PathBuf::from(p)];
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = exe_template_dir() {
        dirs.push(d);
    }
    if let Some(d) = config_dir() {
        dirs.push(d.join("templates"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("templates"));
    }
    dirs.dedup();
    dirs
}
/// 读取用户模板目录下的全部 .toml（按文件名排序，解析失败给出文件名）
pub fn load_user_templates(dir: &Path) -> Result<Vec<(PathBuf, Config)>> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    // 目录不存在或没有权限时直接跳过；模板全缺失会在 load() 末尾统一报错。
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Ok(out);
    };
    let mut entries: Vec<PathBuf> = read_dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .map(|e| e.eq_ignore_ascii_case("toml"))
                    .unwrap_or(false)
        })
        .collect();
    entries.sort();
    for p in entries {
        let text = std::fs::read_to_string(&p)
            .with_context(|| format!("读取模板文件失败：{}", p.display()))?;
        let cfg = parse(&text, &p.display().to_string())?;
        out.push((p, cfg));
    }
    Ok(out)
}

/// 加载并合并配置
pub fn load(explicit: Option<PathBuf>) -> Result<Loaded> {
    let mut config = parse(BASE_CONFIG, "<builtin psqc.toml>")?;

    // 发行版自带的 psqc.toml：和 exe 同目录，用户可以直接改默认作者、groupId 等设置。
    if let Some(p) = exe_config_path() {
        if let Ok(text) = std::fs::read_to_string(&p) {
            let part = parse(&text, &p.display().to_string())?;
            config.settings.merge_from(&part.settings);
            for t in part.templates {
                merge_template(&mut config.templates, t);
            }
        }
    }

    // 模板全部来自外部目录：发行版 `templates/`、用户配置目录、当前目录。
    // 这样用户可以直接编辑 exe 同级的 TOML，改完立即生效。
    let exe_dir = exe_template_dir();
    let mut user_templates = Vec::new();
    let mut seen_files: Vec<PathBuf> = Vec::new();
    let mut builtin_count = 0usize;
    let mut custom_count = 0usize;

    for dir in template_dirs() {
        let is_builtin = exe_dir.as_ref().is_some_and(|d| d == &dir);
        for (path, part) in load_user_templates(&dir)? {
            let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen_files.contains(&key) {
                continue;
            }
            seen_files.push(key);
            if is_builtin {
                builtin_count += part.templates.len();
            } else {
                custom_count += part.templates.len();
                user_templates.push(path.clone());
            }
            for t in part.templates {
                merge_template(&mut config.templates, t);
            }
        }
    }

    let path = find_user_config(explicit)?;
    let user = match &path {
        Some(p) => {
            let text = std::fs::read_to_string(p)
                .with_context(|| format!("读取配置文件失败：{}", p.display()))?;
            Some(parse(&text, &p.display().to_string())?)
        }
        None => None,
    };

    if let Some(u) = &user {
        config.settings.merge_from(&u.settings);
        for t in &u.templates {
            merge_template(&mut config.templates, t.clone());
        }
    }

    if config.templates.is_empty() {
        anyhow::bail!(
            "没有找到任何模板。请把发行版的 `templates/` 目录放在 psqc 可执行文件旁边，\
             或设置 PSQC_TEMPLATES_DIR 指向模板目录。"
        );
    }

    // 兜底校验：id 不能为空、不能重复
    let mut seen = std::collections::HashSet::new();
    for t in &config.templates {
        if t.id.trim().is_empty() {
            anyhow::bail!("存在 id 为空的模板，请检查配置");
        }
        if t.id.trim() != t.id {
            anyhow::bail!("模板 id 首尾不能有空白：{:?}", t.id);
        }
        if !seen.insert(t.id.to_ascii_lowercase()) {
            anyhow::bail!("模板 id 重复：{}", t.id);
        }
    }

    Ok(Loaded {
        config,
        source: path,
        user,
        user_templates,
        builtin_count,
        custom_count,
    })
}

fn merge_template(list: &mut Vec<Template>, t: Template) {
    if let Some(slot) = list.iter_mut().find(|x| x.id.eq_ignore_ascii_case(&t.id)) {
        *slot = t;
    } else {
        list.push(t);
    }
}

/// 供 `config init` 使用：带注释的初始配置
pub fn starter_config() -> String {
    BASE_CONFIG.to_string()
}

/// 把语言写回配置文件（默认写入用户配置目录），保留已有注释与模板
pub fn set_language(code: &str, explicit: Option<&Path>) -> Result<PathBuf> {
    let path = match explicit {
        Some(p) => p.to_path_buf(),
        None => {
            let dir = config_dir()
                .context("找不到用户配置目录，请用 `psqc lang <code> --config <路径>` 指定文件")?;
            std::fs::create_dir_all(&dir)
                .with_context(|| format!("创建配置目录失败：{}", dir.display()))?;
            dir.join("psqc.toml")
        }
    };

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("创建目录失败：{}", parent.display()))?;
        }
    }

    let existing = if path.exists() {
        std::fs::read_to_string(&path)
            .with_context(|| format!("读取配置文件失败：{}", path.display()))?
    } else {
        String::new()
    };

    let mut doc = existing
        .parse::<toml_edit::DocumentMut>()
        .with_context(|| format!("解析配置文件失败：{}", path.display()))?;

    let needs_header = doc.get("settings").is_none();
    if needs_header {
        doc["settings"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    doc["settings"]["language"] = toml_edit::value(code);

    // 新文件加一行说明，避免用户不知道这文件从哪来
    let mut text = doc.to_string();
    if existing.trim().is_empty() {
        text = format!(
            "# psqc 用户配置（由 `psqc lang` 生成）\n# 可在此定义 [settings] 与自定义模板\n\n{text}"
        );
    }

    std::fs::write(&path, text).with_context(|| format!("写入配置文件失败：{}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_language_keeps_comments() {
        let dir = std::env::temp_dir().join(format!("psqc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("psqc.toml");
        std::fs::write(
            &path,
            "# hello\n[settings]\nauthor = \"me\"\n\n[[templates]]\nid = \"x\"\nname = \"X\"\n",
        )
        .unwrap();

        let out = set_language("ja", Some(&path)).unwrap();
        assert_eq!(out, path);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# hello"), "注释应保留");
        assert!(text.contains("author = \"me\""), "其它字段应保留");
        assert!(text.contains("id = \"x\""), "模板应保留");
        assert!(text.contains("language = \"ja\""));
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.settings.language.as_deref(), Some("ja"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
