//! 生成历史与安全撤销（只删除 psqc 自己创建、且至今仍为空壳的文件/目录）

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub time: String,
    pub template: String,
    pub name: String,
    pub path: String,
    /// 本次由 psqc 新建（或覆盖）的相对文件路径，用于安全撤销
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub dirs: Vec<String>,
    #[serde(default)]
    pub elapsed_ms: u64,
}

#[derive(Debug, Default)]
pub struct UndoReport {
    pub removed_files: usize,
    pub removed_dirs: usize,
    pub removed_root: bool,
    pub kept_files: usize,
}

pub fn history_path() -> Option<PathBuf> {
    crate::config::config_dir().map(|d| d.join("history.json"))
}

pub fn load() -> Vec<HistoryEntry> {
    let Some(p) = history_path() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(&p) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<HistoryEntry>>(&text).unwrap_or_default()
}

pub fn save(list: &[HistoryEntry]) -> Result<()> {
    let p = history_path().ok_or_else(|| anyhow::anyhow!("无法确定配置目录"))?;
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(list)?;
    std::fs::write(&p, text).with_context(|| format!("写入历史失败：{}", p.display()))?;
    Ok(())
}

pub fn append(entry: HistoryEntry) {
    let mut list = load();
    list.push(entry);
    let len = list.len();
    if len > 200 {
        list.drain(0..len - 200);
    }
    // 历史写入失败不应影响主要功能
    let _ = save(&list);
}

pub fn pop_last() -> Result<Option<HistoryEntry>> {
    let mut list = load();
    let Some(entry) = list.pop() else {
        return Ok(None);
    };
    save(&list)?;
    Ok(Some(entry))
}

/// 安全撤销：只删除记录在案的文件；目录仅在为空时删除；用户新增的内容一律保留
pub fn undo_entry(entry: &HistoryEntry) -> UndoReport {
    let mut rep = UndoReport::default();
    let root = PathBuf::from(&entry.path);
    for rel in &entry.files {
        // 防路径穿越：只允许项目根内的相对路径
        let p = root.join(rel);
        let inside = crate::scaffold::normalize_rel(rel)
            .map(|r| root.join(r) == p)
            .unwrap_or(false);
        if !inside {
            rep.kept_files += 1;
            continue;
        }
        if p.is_file() {
            if std::fs::remove_file(&p).is_ok() {
                rep.removed_files += 1;
            } else {
                rep.kept_files += 1;
            }
        }
    }
    // 由深到浅清理空目录
    let mut dirs: Vec<String> = entry.dirs.clone();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.matches('/').count()));
    dirs.dedup();
    for rel in &dirs {
        let p = root.join(rel);
        if p.is_dir() && is_empty_dir(&p) && std::fs::remove_dir(&p).is_ok() {
            rep.removed_dirs += 1;
        }
    }
    // 清理文件所在目录链上的空目录
    let mut parents: Vec<PathBuf> = entry
        .files
        .iter()
        .filter_map(|f| root.join(f).parent().map(|p| p.to_path_buf()))
        .collect();
    parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    parents.dedup();
    for p in parents {
        if p.starts_with(&root)
            && p != root
            && p.is_dir()
            && is_empty_dir(&p)
            && std::fs::remove_dir(&p).is_ok()
        {
            rep.removed_dirs += 1;
        }
    }
    if root.is_dir() && is_empty_dir(&root) && std::fs::remove_dir(&root).is_ok() {
        rep.removed_root = true;
    }
    rep
}

fn is_empty_dir(p: &Path) -> bool {
    std::fs::read_dir(p)
        .map(|mut i| i.next().is_none())
        .unwrap_or(false)
}
