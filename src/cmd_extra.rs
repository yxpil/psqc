//! 附加子命令：pkg / version / update
//!
//! 单独放一个文件，避免 main.rs 继续膨胀。

use std::path::PathBuf;

use anyhow::Result;

use crate::cli::{PkgArgs, UpdateArgs, VersionArgs};
use crate::model::Config;
use crate::pkg;
use crate::ui::Ui;
use crate::update;

/// psqc pkg <tool> [--dry-run]
pub fn cmd_pkg(args: PkgArgs, ui: &Ui) -> Result<i32> {
    let tool = args.tool.trim();
    if tool.is_empty() {
        println!("{}", ui.err("请给出工具名，例如：psqc pkg go"));
        return Ok(2);
    }
    let managers = pkg::detect();
    if managers.is_empty() {
        println!(
            "{}",
            ui.warn(
                "本机没有检测到可用的包管理器（winget / brew / apt / pacman / pip / cargo / npm）"
            )
        );
        for line in pkg::manual_hint(tool) {
            println!("  {} {}", ui.dim("·"), line);
        }
        return Ok(1);
    }

    println!();
    println!(" {} {}", ui.star(), ui.bold("包管理器"));
    println!("  {}", ui.rule(72));
    println!(
        "  {} {}",
        ui.dim("本机可用："),
        ui.accent(
            &managers
                .iter()
                .map(|m| m.name())
                .collect::<Vec<_>>()
                .join(" / ")
        )
    );

    match pkg::plan(tool) {
        Some((mgr, pkg_name)) => {
            println!(
                "  {} {}",
                ui.dim("将执行："),
                ui.bold(&mgr.command(&pkg_name))
            );
        }
        None => {
            println!("  {}", ui.warn(&format!("没有 {tool} 的自动安装配方")));
            for line in pkg::manual_hint(tool) {
                println!("  {} {}", ui.dim("·"), line);
            }
            return Ok(1);
        }
    }
    println!();

    if args.dry_run {
        println!("  {}", ui.dim("--dry-run：没有真的执行"));
        return Ok(0);
    }
    let ok = pkg::install_verbose(tool, ui);
    println!();
    if ok {
        println!("  {}", ui.ok(&format!("{tool} 已就绪")));
        Ok(0)
    } else {
        println!("  {}", ui.err(&format!("{tool} 安装未完成")));
        Ok(1)
    }
}

/// psqc version
pub fn cmd_version(cfg: &Config, args: VersionArgs, ui: &Ui) -> Result<i32> {
    let cur = update::current();
    let langs: std::collections::BTreeSet<&str> =
        cfg.templates.iter().map(|t| t.language.as_str()).collect();
    let cfg_dir = crate::config::config_dir();
    let tpl_dirs: Vec<PathBuf> = crate::config::template_dirs();
    let cached = update::cached();
    let newer = update::newer_cached();

    if args.json {
        let out = serde_json::json!({
            "version": cur,
            "target": update::target_triple(),
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "templates": cfg.templates.len(),
            "languages": langs.len(),
            "config_dir": cfg_dir.as_ref().map(|p| p.display().to_string()),
            "template_dirs": tpl_dirs.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            "latest_known": cached.as_ref().map(|c| c.latest.clone()),
            "update_available": newer,
            "release_url": cached.map(|c| c.url),
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(0);
    }

    println!();
    println!(" {} {}", ui.star(), ui.bold("psqc"));
    println!("  {}", ui.rule(72));
    println!(
        "  {} {}",
        ui.dim(&crate::ui::pad("版本", 10)),
        ui.accent_bold(&format!("v{cur}"))
    );
    println!(
        "  {} {}",
        ui.dim(&crate::ui::pad("目标平台", 10)),
        ui.bold(update::target_triple())
    );
    println!(
        "  {} {} 个 · {} 种语言",
        ui.dim(&crate::ui::pad("模板", 10)),
        cfg.templates.len(),
        langs.len()
    );
    if let Some(d) = &cfg_dir {
        println!(
            "  {} {}",
            ui.dim(&crate::ui::pad("配置目录", 10)),
            ui.path(&d.display().to_string())
        );
    }
    for d in &tpl_dirs {
        println!(
            "  {} {}",
            ui.dim(&crate::ui::pad("模板目录", 10)),
            ui.path(&d.display().to_string())
        );
    }
    println!(
        "  {} {}",
        ui.dim(&crate::ui::pad("包管理器", 10)),
        ui.dim(&pkg::describe_managers())
    );
    match &newer {
        Some(v) => println!(
            "  {} {}",
            ui.dim(&crate::ui::pad("更新", 10)),
            ui.accent(&format!("发现新版本 v{v}：psqc update --download"))
        ),
        None => match &cached {
            Some(c) => println!(
                "  {} {}",
                ui.dim(&crate::ui::pad("更新", 10)),
                ui.dim(&format!(
                    "已是最新（上次检查 {}/24h 内，v{}）",
                    c.checked, c.latest
                ))
            ),
            None => println!(
                "  {} {}",
                ui.dim(&crate::ui::pad("更新", 10)),
                ui.dim("还没检查过：psqc update")
            ),
        },
    }
    println!();
    Ok(0)
}

/// psqc update [--force] [--download [DIR]] [--json]
pub fn cmd_update(args: UpdateArgs, ui: &Ui) -> Result<i32> {
    let cur = update::current();
    let info = match update::check(args.force) {
        Ok(i) => i,
        Err(e) => {
            if args.json {
                println!(
                    "{}",
                    serde_json::json!({"current": cur, "error": format!("{e}")})
                );
            } else {
                println!("  {}", ui.err(&format!("检查更新失败：{e:#}")));
                println!(
                    "  {}",
                    ui.dim("可以手动打开 https://github.com/yxpil/psqc/releases 看看")
                );
            }
            return Ok(1);
        }
    };
    let newer = update::is_newer(&info.latest, cur);

    if args.json {
        println!(
            "{}",
            serde_json::json!({
                "current": cur,
                "latest": info.latest,
                "update_available": newer,
                "release_url": info.url,
                "asset": update::asset_name(),
                "asset_url": update::asset_url(&info.latest),
                "checked": info.checked,
            })
        );
        return Ok(0);
    }

    println!();
    println!(" {} {}", ui.star(), ui.bold("检查更新"));
    println!("  {}", ui.rule(72));
    println!(
        "  {} {}  {} {}",
        ui.dim("当前"),
        ui.bold(&format!("v{cur}")),
        ui.dim("最新"),
        ui.accent_bold(&format!("v{}", info.latest))
    );
    println!(
        "  {} {}",
        ui.dim(&crate::ui::pad("页面", 8)),
        ui.dim(&info.url)
    );
    println!(
        "  {} {}",
        ui.dim(&crate::ui::pad("资产", 8)),
        ui.dim(&update::asset_name())
    );
    println!();

    if !newer {
        println!("  {}", ui.ok("已经是最新版本，无需更新"));
        return Ok(0);
    }

    println!(
        "  {} {}",
        ui.accent_bold("有新版本"),
        ui.dim("可以下载当前平台的压缩包，解压后替换旧的 psqc 可执行文件")
    );

    if let Some(dir) = args.download {
        let dir = if dir.is_absolute() {
            dir
        } else {
            std::env::current_dir()?.join(dir)
        };
        match update::download(&info.latest, &dir) {
            Ok(path) => {
                println!("  {}", ui.ok(&format!("已下载：{}", path.display())));
                println!(
                    "  {}",
                    ui.dim("解压后把 psqc（Windows 为 psqc.exe）放到 PATH 里即可")
                );
                return Ok(0);
            }
            Err(e) => {
                println!("  {}", ui.err(&format!("下载失败：{e:#}")));
                return Ok(1);
            }
        }
    }

    println!(
        "  {} {}",
        ui.dim("下载："),
        ui.accent(&format!(
            "psqc update --download \"{}\"",
            std::env::temp_dir().to_string_lossy()
        ))
    );
    println!("  {} {}", ui.dim("或手动："), ui.dim(&info.url));
    Ok(0)
}
