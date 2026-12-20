//! 版本信息与检查更新
//!
//! 直接用系统自带的 curl 访问 GitHub Releases，不引入 HTTP 客户端依赖；
//! 结果缓存 24 小时（`%APPDATA%\psqc\update.json`），启动时只读缓存，不阻塞界面。

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

pub const REPO: &str = "yxpil/psqc";
const CHECK_INTERVAL_SECS: i64 = 24 * 3600;

pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// 当前平台三元组（用于挑选 Release 资产）
pub fn target_triple() -> &'static str {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        "x86_64-pc-windows-msvc"
    }
    #[cfg(all(windows, target_arch = "aarch64"))]
    {
        "aarch64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "aarch64-apple-darwin"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "x86_64-apple-darwin"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "x86_64-unknown-linux-musl"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "aarch64-unknown-linux-musl"
    }
    #[cfg(not(any(
        all(windows, target_arch = "x86_64"),
        all(windows, target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
    )))]
    {
        "unknown"
    }
}

/// Release 资产名，例如 psqc-x86_64-pc-windows-msvc.zip
pub fn asset_name() -> String {
    let ext = if cfg!(windows) { "zip" } else { "tar.gz" };
    format!("psqc-{}.{ext}", target_triple())
}

pub fn asset_url(latest: &str) -> String {
    format!(
        "https://github.com/{REPO}/releases/download/v{latest}/{}",
        asset_name()
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    /// 最新版本号（不带 v）
    pub latest: String,
    /// Release 页面
    pub url: String,
    /// 检查时间（unix 秒）
    pub checked: i64,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn cache_path() -> Option<PathBuf> {
    crate::config::config_dir().map(|d| d.join("update.json"))
}

pub fn cached() -> Option<Info> {
    let text = std::fs::read_to_string(cache_path()?).ok()?;
    serde_json::from_str::<Info>(&text).ok()
}

/// 缓存里有没有比当前更新的版本（界面底部用，不联网）
pub fn newer_cached() -> Option<String> {
    let info = cached()?;
    if is_newer(&info.latest, current()) {
        Some(info.latest)
    } else {
        None
    }
}

/// 语义化版本比较：a 是否比 b 新
pub fn is_newer(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim_start_matches('v')
            .split(['.', '-', '+'])
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let (x, y) = (parse(a), parse(b));
    for i in 0..x.len().max(y.len()) {
        let (l, r) = (
            x.get(i).copied().unwrap_or(0),
            y.get(i).copied().unwrap_or(0),
        );
        if l != r {
            return l > r;
        }
    }
    false
}

/// 检查更新：缓存 24 小时内直接用，`force` 则强制联网
pub fn check(force: bool) -> Result<Info> {
    if !force {
        if let Some(info) = cached() {
            if now() - info.checked < CHECK_INTERVAL_SECS {
                return Ok(info);
            }
        }
    }
    let info = fetch().context("联网检查更新失败（需要能访问 GitHub，且系统里有 curl）")?;
    if let Some(p) = cache_path() {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(&info) {
            let _ = std::fs::write(&p, text);
        }
    }
    Ok(info)
}

fn curl_json(url: &str) -> Option<String> {
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "8",
            "-H",
            "User-Agent: psqc-updater",
            "-H",
            "Accept: application/vnd.github+json",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

fn fetch() -> Option<Info> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let text = curl_json(&url)?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let tag = v
        .get("tag_name")?
        .as_str()?
        .trim_start_matches('v')
        .to_string();
    let html = v
        .get("html_url")
        .and_then(|h| h.as_str())
        .unwrap_or("https://github.com/yxpil/psqc/releases")
        .to_string();
    Some(Info {
        latest: tag,
        url: html,
        checked: now(),
    })
}

/// 下载当前平台的 Release 资产到 `dest_dir`，返回文件路径
pub fn download(version: &str, dest_dir: &std::path::Path) -> Result<PathBuf> {
    let url = asset_url(version);
    let name = asset_name();
    let dest = dest_dir.join(&name);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    println!("  下载 {url}");
    let status = Command::new("curl")
        .args(["-fL", "--retry", "2", "--connect-timeout", "10", "-o"])
        .arg(&dest)
        .arg(&url)
        .stdin(Stdio::null())
        .status()
        .context("无法启动 curl（Windows 10+ / macOS / 主流 Linux 都自带）")?;
    if !status.success() {
        bail!("下载失败（HTTP 状态非 2xx，或资产 {name} 不存在）");
    }
    let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        bail!("下载到的文件是空的");
    }
    let mut out = std::io::stdout();
    let _ = writeln!(out, "  已保存：{}（{} KB）", dest.display(), size / 1024);
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("2.3.1", "2.3.0"));
        assert!(is_newer("2.10.0", "2.9.9"));
        assert!(!is_newer("2.2.0", "2.2.0"));
        assert!(!is_newer("1.9.0", "2.0.0"));
        assert!(is_newer("v3.0.0", "2.99.99"));
    }

    #[test]
    fn asset_names_are_platform_specific() {
        let n = asset_name();
        assert!(n.starts_with("psqc-"));
        assert!(n.ends_with(".zip") || n.ends_with(".tar.gz"));
        assert!(asset_url("9.9.9").contains("/download/v9.9.9/"));
    }
}
