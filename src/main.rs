//! psqc 主程序：命令行解析与各子命令实现

mod anim;
mod cli;
mod cmd_extra;
mod config;
mod deps;
mod folder;
mod history;
mod i18n;
mod model;
mod pkg;
mod runner;
mod scaffold;
mod shortcuts;
mod smart;
mod tree;
mod tui;
mod ui;
mod update;
mod vars;

use anyhow::{bail, Context, Result};
use chrono::Local;
use clap::{CommandFactory, Parser};
use cli::{
    Cli, Cmd, ConfigCmd, HistoryArgs, ListArgs, NewArgs, PackArgs, RunArgs, SearchArgs, SyncArgs,
    UiArgs, UndoArgs,
};
use model::{Config, Defaults, Template};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use ui::Ui;

const SUBCOMMANDS: &[&str] = &[
    "new",
    "create",
    "c",
    "init",
    "list",
    "ls",
    "templates",
    "search",
    "find",
    "info",
    "deps",
    "dep",
    "dependencies",
    "ui",
    "pick",
    "tui",
    "explore",
    "pack",
    "case",
    "save",
    "sync",
    "update",
    "apply",
    "history",
    "undo",
    "doctor",
    "config",
    "export",
    "run",
    "pkg",
    "install",
    "version",
    "ver",
    "completions",
    "lang",
    "help",
];

fn main() {
    // Unix：把 SIGPIPE 恢复成默认行为，`psqc list | head` 这类管道才不会被 Rust 的
    // EPIPE panic 打断（不引入 libc 依赖，直接声明 signal）
    #[cfg(unix)]
    {
        extern "C" {
            fn signal(sig: i32, handler: usize) -> usize;
        }
        unsafe {
            signal(13, 0); // SIGPIPE = 13, SIG_DFL = 0
        }
    }

    // 管道下游提前关闭（`psqc list | head`）时不要甩一屏 panic：
    // 当成正常结束，静默退出 0
    std::panic::set_hook(Box::new(|info| {
        let payload = info
            .payload()
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| info.payload().downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        let broken_pipe = payload.contains("failed printing to stdout")
            || payload.contains("failed printing to stderr")
            || payload.contains("Broken pipe")
            || payload.contains("管道正在被关闭")
            || payload.contains("os error 232")
            || payload.contains("os error 32");
        if broken_pipe {
            std::process::exit(0);
        }
        eprintln!("psqc 内部错误：{payload}");
        if let Some(loc) = info.location() {
            eprintln!("  位置：{}:{}:{}", loc.file(), loc.line(), loc.column());
        }
    }));

    let raw: Vec<OsString> = std::env::args_os().collect();
    let cfg_arg = scan_config_arg(&raw);
    let lang_arg = scan_lang_arg(&raw);

    let loaded = match config::load(cfg_arg) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("psqc: 配置加载失败：{e:#}");
            std::process::exit(2);
        }
    };

    i18n::init(
        loaded.config.settings.language.as_deref(),
        lang_arg.as_deref(),
    );

    let argv = preprocess(raw);
    let cli = Cli::parse_from(argv);
    i18n::init(
        loaded.config.settings.language.as_deref(),
        cli.lang.as_deref().or(lang_arg.as_deref()),
    );
    let ui = Ui::new(cli.no_color);
    let animate = anim::enabled(cli.no_anim);

    let code = match run(cli, &loaded, &ui, animate) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{} {e}", ui.err(i18n::t("common.error")));
            eprintln!("{}", ui.dim(i18n::t("common.tip")));
            1
        }
    };
    std::process::exit(code);
}

/// 在 clap 之前找出 --lang，让早于 `Cli::parse_from` 的输出（配置错误等）也用对语言
fn scan_lang_arg(args: &[OsString]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].to_string_lossy();
        if a == "--lang" {
            return args.get(i + 1).map(|s| s.to_string_lossy().to_string());
        }
        if let Some(rest) = a.strip_prefix("--lang=") {
            return Some(rest.to_string());
        }
        i += 1;
    }
    None
}

/// 允许 `psqc javaweb my-app`、`psqc --no-color javaweb my-app` 这种省略 new 的写法
fn preprocess(mut args: Vec<OsString>) -> Vec<OsString> {
    if args.len() < 2 {
        return args;
    }
    let mut i = 1usize;
    while i < args.len() {
        let s = args[i].to_string_lossy().to_string();
        if s == "--config" || s == "-C" {
            i += 2;
            continue;
        }
        if s == "--lang" {
            i += 2;
            continue;
        }
        if s.starts_with('-') {
            i += 1;
            continue;
        }
        // 第一个位置参数
        if !SUBCOMMANDS.iter().any(|c| c.eq_ignore_ascii_case(&s)) {
            args.insert(i, OsString::from("new"));
        }
        break;
    }
    args
}

/// 在 clap 之前先找出 --config，因为要先加载配置才能识别模板别名
fn scan_config_arg(args: &[OsString]) -> Option<PathBuf> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].to_string_lossy();
        if a == "--config" || a == "-C" {
            return args.get(i + 1).map(PathBuf::from);
        }
        if let Some(rest) = a.strip_prefix("--config=") {
            return Some(PathBuf::from(rest));
        }
        i += 1;
    }
    None
}

fn run(cli: Cli, loaded: &config::Loaded, ui: &Ui, animate: bool) -> Result<i32> {
    let cfg = &loaded.config;
    let defaults = Defaults::from(&cfg.settings);

    match cli.cmd {
        None => {
            if std::io::stdout().is_terminal() && std::io::stdin().is_terminal() {
                let args = UiArgs {
                    dir: None,
                    template: None,
                    git_init: false,
                };
                cmd_ui(cfg, &defaults, args, ui, animate, loaded.source.clone())
            } else {
                print_help(ui, cfg)?;
                Ok(0)
            }
        }
        Some(Cmd::New(args)) => cmd_new(cfg, &defaults, args, ui, animate),
        Some(Cmd::Run(args)) => cmd_run(cfg, &defaults, args, ui),
        Some(Cmd::List(args)) => cmd_list(loaded, args, ui),
        Some(Cmd::Search(args)) => cmd_search(cfg, args, ui),
        Some(Cmd::Info { template, json }) => cmd_info(cfg, &defaults, &template, json, ui),
        Some(Cmd::Deps(args)) => cmd_deps(cfg, args, ui),
        Some(Cmd::Ui(args)) => cmd_ui(cfg, &defaults, args, ui, animate, loaded.source.clone()),
        Some(Cmd::Pack(args)) => cmd_pack(cfg, loaded, args, ui),
        Some(Cmd::Sync(args)) => cmd_sync(cfg, &defaults, args, ui, animate),
        Some(Cmd::History(args)) => cmd_history(args, ui),
        Some(Cmd::Undo(args)) => cmd_undo(args, ui),
        Some(Cmd::Doctor { json, fix }) => cmd_doctor(cfg, json, fix, ui),
        Some(Cmd::Pkg(args)) => cmd_extra::cmd_pkg(args, ui),
        Some(Cmd::Version(args)) => cmd_extra::cmd_version(cfg, args, ui),
        Some(Cmd::Update(args)) => cmd_extra::cmd_update(args, ui),
        Some(Cmd::Config(action)) => cmd_config(cfg, loaded, action, ui),
        Some(Cmd::Export { out, force }) => cmd_export(cfg, out, force, ui),
        Some(Cmd::Completions { shell }) => {
            let mut cmd = Cli::command();
            clap_complete::generate(shell, &mut cmd, "psqc", &mut std::io::stdout());
            Ok(0)
        }
        Some(Cmd::Lang(args)) => cmd_lang(loaded, args, ui),
    }
}

// ---------------------------------------------------------------- 公共辅助

fn parse_vars(raw: &[String]) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for item in raw {
        let (k, v) = item
            .split_once('=')
            .with_context(|| format!("--var 需要 KEY=VALUE 形式，收到：{item}"))?;
        if k.trim().is_empty() {
            bail!("--var 的 key 不能为空：{item}");
        }
        out.push((k.trim().to_string(), v.to_string()));
    }
    Ok(out)
}

fn resolve_base(explicit: Option<PathBuf>, defaults: &Defaults, cwd: &Path) -> PathBuf {
    let raw_base = explicit.unwrap_or_else(|| defaults.output_dir.clone());
    if raw_base.is_absolute() {
        raw_base
    } else if raw_base.as_os_str() == "." || raw_base.as_os_str().is_empty() {
        cwd.to_path_buf()
    } else {
        cwd.join(raw_base)
    }
}

/// 把命令行里的 key 解析为绝对文件夹路径（相对当前目录）
fn folder_path_from_key(key: &str, cwd: &Path) -> PathBuf {
    let p = PathBuf::from(key.trim().trim_matches('"'));
    if p.is_absolute() {
        p
    } else {
        cwd.join(p)
    }
}

/// 是否是「文件夹即模板」场景
fn is_folder_key(cfg: &Config, key: &str, cwd: &Path) -> Option<PathBuf> {
    let k = key.trim();
    if k.is_empty() {
        return None;
    }
    if folder::looks_like_path(k) {
        return Some(folder_path_from_key(k, cwd));
    }
    if smart::exact(cfg, k).is_some() {
        return None;
    }
    let p = cwd.join(k);
    if p.is_dir() {
        return Some(p);
    }
    None
}

fn default_name_for(t: &Template) -> String {
    t.default_name
        .clone()
        .unwrap_or_else(|| format!("{}-app", t.id))
}

fn prompt_name(default: &str, ui: &Ui) -> Option<String> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return None;
    }
    println!();
    print!(
        "{} {} {} ",
        ui.accent("❯"),
        ui.bold("工程名"),
        ui.dim(&format!("[{default}]"))
    );
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).ok()? == 0 {
        return None;
    }
    let value = line.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

// ---------------------------------------------------------------- new

struct CreateOpts {
    key: String,
    name: Option<String>,
    base: PathBuf,
    force: bool,
    dry_run: bool,
    git: bool,
    yes: bool,
    vars: Vec<(String, String)>,
    desc: Option<String>,
    no_smart: bool,
    excludes: Vec<String>,
    no_tree: bool,
    json: bool,
    run: bool,
    run_all: bool,
    no_run: bool,
    auto_fix: bool,
    wizard: bool,
    options: Vec<String>,
}

fn cmd_new(
    cfg: &Config,
    defaults: &Defaults,
    args: NewArgs,
    ui: &Ui,
    animate: bool,
) -> Result<i32> {
    let cwd = std::env::current_dir()?;
    let mut options: Vec<String> = Vec::new();
    for raw in &args.options {
        for part in raw.split(',') {
            let p = part.trim();
            if !p.is_empty() {
                options.push(p.to_string());
            }
        }
    }
    if args.all_options {
        options.push("all".to_string());
    }
    let opts = CreateOpts {
        key: args.template,
        name: args.name,
        base: resolve_base(args.dir, defaults, &cwd),
        force: args.force,
        dry_run: args.dry_run,
        git: args.git_init || defaults.git_init,
        yes: args.yes,
        vars: parse_vars(&args.vars)?,
        desc: args.desc,
        no_smart: args.no_smart,
        excludes: args.excludes,
        no_tree: args.no_tree,
        json: args.json,
        run: args.run,
        run_all: args.run_all,
        no_run: args.no_run,
        auto_fix: args.auto_fix,
        wizard: args.wizard,
        options,
    };
    do_create(cfg, defaults, opts, ui, animate)
}

enum CreateSource {
    Tpl(Template),
    Folder {
        path: PathBuf,
        meta: folder::FolderMeta,
        folder_name: String,
    },
}

impl CreateSource {
    fn default_name(&self) -> String {
        match self {
            CreateSource::Tpl(t) => default_name_for(t),
            CreateSource::Folder {
                meta, folder_name, ..
            } => meta.default_name.clone().unwrap_or_else(|| {
                let s = vars::slugify(folder_name);
                if s.is_empty() {
                    "project".to_string()
                } else {
                    s
                }
            }),
        }
    }
}

fn do_create(
    cfg: &Config,
    defaults: &Defaults,
    mut opts: CreateOpts,
    ui: &Ui,
    animate: bool,
) -> Result<i32> {
    let wall = Instant::now();
    let cwd = std::env::current_dir()?;

    // --desc 注入为 description 变量（显式 --var description=... 优先）
    if let Some(d) = opts.desc.clone() {
        if !opts.vars.iter().any(|(k, _)| k == "description") {
            opts.vars.push(("description".to_string(), d));
        }
    }

    // 1) 解析来源：文件夹 or 模板
    let mut approx_note: Option<String> = None;
    let src: CreateSource = if let Some(fp) = is_folder_key(cfg, &opts.key, &cwd) {
        if !fp.exists() {
            bail!("文件夹不存在：{}", fp.display());
        }
        if !fp.is_dir() {
            bail!("不是文件夹：{}", fp.display());
        }
        let meta = folder::read_meta(&fp)?;
        let folder_name = fp
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "template".to_string());
        CreateSource::Folder {
            path: fp,
            meta,
            folder_name,
        }
    } else {
        let r = smart::resolve(cfg, &opts.key)?;
        if r.approx {
            approx_note = Some(format!(
                "「{}」按智能匹配选中了 {}（{}）",
                opts.key, r.tpl.id, r.reason
            ));
        }
        CreateSource::Tpl(r.tpl.clone())
    };

    // 1.5) 向导：依次确认名称、包名前缀、作者、描述（都要按回车默认值可跳过）
    if opts.wizard
        && !opts.json
        && std::io::stdin().is_terminal()
        && std::io::stdout().is_terminal()
    {
        println!();
        println!("  {}", ui.accent_bold("创建向导"));
        println!(
            "  {}",
            ui.dim("方括号里是默认值，回车即用；直接 Ctrl+C 可放弃")
        );
        let dn = src.default_name();
        let cur = opts.name.clone().unwrap_or_default();
        let name_in = ask_text(ui, "工程名", if cur.is_empty() { &dn } else { &cur });
        if !name_in.trim().is_empty() {
            opts.name = Some(name_in.trim().to_string());
        }
        let group = ask_text(ui, "包名前缀 / 组织域名", &defaults.group);
        let author = ask_text(ui, "作者", &defaults.author);
        let desc = ask_text(ui, "一句话描述", "");
        for (k, v) in [
            ("group".to_string(), group),
            ("author".to_string(), author),
            ("description".to_string(), desc),
        ] {
            if v.trim().is_empty() {
                continue;
            }
            if !opts.vars.iter().any(|(kk, _)| kk == &k) {
                opts.vars.push((k, v.trim().to_string()));
            }
        }
        if let CreateSource::Tpl(t) = &src {
            if !t.options.is_empty() && opts.options.is_empty() {
                opts.options = ask_options(t, ui);
            }
        }
        println!();
    }
    // 2) 工程名
    let default_name = src.default_name();
    let user_given = opts
        .name
        .as_ref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let mut explicit = user_given;
    let mut name = if user_given {
        opts.name.clone().unwrap().trim().to_string()
    } else if !opts.yes
        && !opts.json
        && std::io::stdin().is_terminal()
        && std::io::stdout().is_terminal()
    {
        match prompt_name(&default_name, ui) {
            Some(v) => {
                explicit = true;
                v
            }
            None => default_name.clone(),
        }
    } else {
        default_name.clone()
    };
    if name.is_empty() {
        name = default_name.clone();
    }
    if name.contains('/') || name.contains('\\') {
        bail!("工程名不能包含路径分隔符：{name}");
    }

    // 3) 自动避让已存在的同名目录（仅当名字不是用户明确指定时）
    let mut auto_renamed_from: Option<String> = None;
    if !opts.force && !explicit {
        let root0 = opts.base.join(&name);
        let occupied = root0.is_dir()
            && std::fs::read_dir(&root0)
                .map(|mut i| i.next().is_some())
                .unwrap_or(false);
        if occupied {
            for i in 2..1000 {
                let cand = format!("{name}-{i}");
                if !opts.base.join(&cand).exists() {
                    auto_renamed_from = Some(name.clone());
                    name = cand;
                    break;
                }
            }
        }
    }

    // 4) 构建计划
    let (plan, requires): (scaffold::Plan, Vec<String>) = match &src {
        CreateSource::Tpl(t) => {
            let chosen = scaffold::resolve_options(t, &opts.options)?;
            let mut req = t.requires.clone();
            for o in &chosen {
                req.extend(o.requires.iter().cloned());
            }
            (
                scaffold::Plan::build(t, &name, &opts.base, defaults, &opts.vars, &opts.options)?,
                req,
            )
        }
        CreateSource::Folder { path, .. } => (
            folder::build_folder_plan(
                path,
                &name,
                &opts.base,
                defaults,
                &opts.vars,
                opts.no_smart,
                &opts.excludes,
            )?,
            Vec::new(),
        ),
    };

    // 5) 头部信息
    if !opts.json {
        print_header(&plan, &src, ui, animate);
        if let Some(n) = &approx_note {
            println!("  {}", ui.dim(&format!("· {n}")));
        }
        if let Some(old) = &auto_renamed_from {
            println!(
                "  {}",
                ui.warn(&format!(
                    "目标「{old}」已存在，自动改用「{name}」（可用 --force 就地覆盖）"
                ))
            );
        }
        let missing = missing_tools(&requires);
        if !missing.is_empty() {
            println!(
                "  {}",
                ui.warn(&format!(
                    "本机未检测到：{}（不影响生成，运行时需要）",
                    missing.join("、")
                ))
            );
        }
        for w in &plan.warnings {
            println!("  {}", ui.warn(w));
        }
    }

    // 6) 执行
    let total = plan.total_files();
    let (summary, real_ms) = if opts.dry_run || opts.json || !animate {
        let s = scaffold::execute(&plan, opts.force, opts.dry_run)?;
        let ms = s.elapsed_ms;
        (s, ms)
    } else {
        let min_ms = (430 + (total as u64 * 5).min(320)).min(800);
        let mut prog = anim::Progress::new(ui, total, min_ms, true);
        let res = scaffold::execute_with(&plan, opts.force, opts.dry_run, &mut |_t, d, label| {
            prog.advance(
                d,
                if label.is_empty() {
                    "收尾中…"
                } else {
                    label
                },
            );
        })?;
        let ms = prog.finish();
        (res, ms)
    };

    // 7) git init
    let mut git_done = false;
    let mut git_err: Option<String> = None;
    if opts.git && !opts.dry_run {
        match scaffold::git_init(&plan.root) {
            Ok(()) => git_done = true,
            Err(e) => git_err = Some(format!("{e}")),
        }
    }

    // 8) 历史记录
    let wall_ms = wall.elapsed().as_millis() as u64;
    if !opts.dry_run && !summary.created_paths.is_empty()
        || (!opts.dry_run && summary.created_dirs > 0)
    {
        let mut files = summary.created_paths.clone();
        files.sort();
        let mut dirs: Vec<String> = plan.dirs.clone();
        for f in &files {
            let mut cur = f.as_str();
            while let Some(i) = cur.rfind('/') {
                cur = &cur[..i];
                if !dirs.iter().any(|d| d == cur) {
                    dirs.push(cur.to_string());
                }
            }
        }
        history::append(history::HistoryEntry {
            time: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            template: plan.template_id.clone(),
            name: plan.name.clone(),
            path: plan.root.display().to_string(),
            files,
            dirs,
            elapsed_ms: wall_ms,
        });
    }

    // 9) JSON
    if opts.json {
        let out = serde_json::json!({
            "template": plan.template_id,
            "template_name": plan.template_name,
            "language": plan.language,
            "name": plan.name,
            "root": plan.root.display().to_string(),
            "dry_run": opts.dry_run,
            "created_files": summary.created_files,
            "updated_files": summary.updated_files,
            "skipped_files": summary.skipped_files,
            "created_dirs": summary.created_dirs,
            "gitkeep": summary.gitkeep,
            "elapsed_ms": summary.elapsed_ms,
            "auto_renamed_from": auto_renamed_from,
            "matched_from": approx_note.as_ref().map(|_| opts.key.clone()),
            "git_init": git_done,
            "run_requested": opts.run || opts.run_all,
            "warnings": plan.warnings,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(0);
    }

    // 10) 结果摘要
    if opts.dry_run {
        println!();
        println!("  {}", ui.yellow(i18n::t("create.dry_run")));
    } else {
        println!();
        let mut parts: Vec<String> = Vec::new();
        if summary.created_files > 0 {
            parts.push(i18n::tf(
                "create.new_files",
                &[("n", summary.created_files.to_string())],
            ));
        }
        if summary.updated_files > 0 {
            parts.push(i18n::tf(
                "create.updated",
                &[("n", summary.updated_files.to_string())],
            ));
        }
        if summary.skipped_files > 0 {
            parts.push(i18n::tf(
                "create.unchanged",
                &[("n", summary.skipped_files.to_string())],
            ));
        }
        if summary.created_dirs > 0 {
            parts.push(i18n::tf(
                "create.dirs",
                &[("n", summary.created_dirs.to_string())],
            ));
        }
        if summary.gitkeep > 0 {
            parts.push(i18n::tf(
                "create.gitkeep",
                &[("n", summary.gitkeep.to_string())],
            ));
        }
        if parts.is_empty() {
            parts.push(i18n::t("create.no_change").to_string());
        }
        let el = wall.elapsed().as_secs_f64();
        println!(
            "  {} {}  {}",
            ui.green("✓"),
            parts.join(", "),
            ui.dim(&i18n::tf(
                "create.elapsed",
                &[("s", format!("{el:.1}")), ("ms", real_ms.to_string())]
            ))
        );
        if git_done {
            println!("  {}", ui.ok(i18n::t("create.git_done")));
        }
        if let Some(e) = &git_err {
            println!(
                "  {}",
                ui.warn(&i18n::tf("create.git_skip", &[("e", e.to_string())]))
            );
        }
    }

    // 11) 目录树
    if !opts.no_tree {
        println!();
        print_tree_block(&plan, ui, animate);
    }

    // 12) 下一步
    if !plan.notes.is_empty() {
        println!();
        println!(
            "  {} {}",
            ui.accent("▎"),
            ui.accent_bold(i18n::t("create.next"))
        );
        for (i, n) in plan.notes.iter().enumerate() {
            println!("   {} {}", ui.dim(&format!("{}.", i + 1)), n);
        }
    }

    // 13) 自动执行后续步骤
    let mut run_out: Option<runner::Outcome> = None;
    if !opts.dry_run && !opts.no_run && !plan.notes.is_empty() {
        let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
        let go = if opts.run || opts.run_all {
            true
        } else if interactive {
            ask_execute(ui, &plan)
        } else {
            false
        };
        if go {
            println!();
            println!(
                "  {} {}",
                ui.accent("▎"),
                ui.accent_bold(i18n::t("create.execute"))
            );
            let o = runner::execute(
                &plan.root,
                &plan.notes,
                &runner::Options {
                    include_dev: opts.run_all,
                    include_other: opts.run_all,
                    auto_fix: opts.auto_fix,
                    retry: Some(format!("psqc run {}", plan.template_id)),
                },
                ui,
            )?;
            runner::print_summary(&o, &plan.root, ui);
            run_out = Some(o);
        }
    }

    if run_out.is_none() {
        println!();
        println!("  {} {}", ui.dim("cd"), ui.accent_bold(&plan.name));
    }

    if animate && !opts.dry_run {
        let el = wall.elapsed().as_secs_f64();
        println!();
        println!(
            "  {} {}",
            ui.star(),
            ui.dim(&format!(
                "{}完成 · 用时 {:.1}s",
                anim::baked_verb(&plan.template_id),
                el
            ))
        );
    }
    let code = match &run_out {
        Some(o) if o.failed > 0 => 1,
        _ => 0,
    };
    Ok(code)
}

/// 一行输入，回车取默认值
fn ask_text(ui: &Ui, label: &str, default: &str) -> String {
    use std::io::{BufRead, Write};
    let head = if default.is_empty() {
        format!("{label}：")
    } else {
        format!("{label} [{default}]：")
    };
    print!("  {} {}", ui.accent("?"), ui.dim(&head));
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return default.to_string();
    }
    let v = line.trim();
    if v.is_empty() {
        default.to_string()
    } else {
        v.to_string()
    }
}

/// 向导里的可选项勾选：输入编号（空格/逗号分隔），all / none，回车用默认。
fn ask_options(tpl: &Template, ui: &Ui) -> Vec<String> {
    use std::io::{BufRead, Write};
    println!("  {}", ui.accent_bold(i18n::t("wizard.options")));
    for (i, o) in tpl.options.iter().enumerate() {
        let mark = if o.default { "●" } else { "○" };
        println!(
            "   {mark} {}. {:<18} {}",
            i + 1,
            o.id,
            ui.dim(o.localized_description())
        );
    }
    print!(
        "  {} {}",
        ui.accent("?"),
        ui.dim(i18n::t("wizard.options_prompt"))
    );
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return Vec::new();
    }
    let line = line.trim();
    if line.is_empty() {
        return Vec::new();
    }
    if line.eq_ignore_ascii_case("all") {
        return vec!["all".into()];
    }
    if line.eq_ignore_ascii_case("none") {
        return vec!["none".into()];
    }
    let mut out = Vec::new();
    for tok in line.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        if let Ok(n) = tok.parse::<usize>() {
            if let Some(o) = tpl.options.get(n.saturating_sub(1)) {
                out.push(o.id.clone());
            }
        } else if tpl.option(tok).is_some() {
            out.push(tok.to_string());
        }
    }
    out
}
/// 询问是否立刻执行「下一步」；默认回车 = 执行
fn ask_execute(ui: &Ui, plan: &scaffold::Plan) -> bool {
    use std::io::{BufRead, Write};
    let count = plan
        .notes
        .iter()
        .filter(|n| runner::Step::parse(n).is_some())
        .count();
    if count == 0 {
        return false;
    }
    print!(
        "   {} ",
        ui.dim(&format!(
            "要现在自动执行上面的步骤吗（{count} 条可执行）？[Y/n]"
        ))
    );
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return false;
    }
    let a = line.trim().to_ascii_lowercase();
    a.is_empty() || a == "y" || a == "yes"
}

fn cmd_run(cfg: &Config, _defaults: &Defaults, args: RunArgs, ui: &Ui) -> Result<i32> {
    let cwd = std::env::current_dir()?;
    let root = match &args.dir {
        Some(d) if d.is_absolute() => d.clone(),
        Some(d) => cwd.join(d),
        None => cwd.clone(),
    };
    if !root.is_dir() {
        bail!("目录不存在：{}", root.display());
    }

    let r = smart::resolve(cfg, &args.template)?;
    if r.tpl.localized_notes().is_empty() {
        println!(
            "  {}",
            ui.warn(&format!("模板 {} 没有登记「下一步」命令", r.tpl.id))
        );
        return Ok(0);
    }

    println!();
    println!(
        "  {} {}",
        ui.accent_bold(i18n::t("create.execute")),
        ui.dim(&format!("· {} · {}", r.tpl.id, root.display()))
    );
    let o = runner::execute(
        &root,
        r.tpl.localized_notes(),
        &runner::Options {
            include_dev: args.dev || args.all,
            include_other: args.all,
            auto_fix: args.auto_fix,
            retry: Some(format!("psqc run {}", r.tpl.id)),
        },
        ui,
    )?;
    runner::print_summary(&o, &root, ui);
    Ok(if o.failed > 0 { 1 } else { 0 })
}

fn print_header(plan: &scaffold::Plan, src: &CreateSource, ui: &Ui, animate: bool) {
    let title_right = format!(
        "{} {} {}",
        plan.template_id,
        ui.lang(&plan.language),
        plan.template_name
    );
    if animate {
        // 开场扫光：✻ psqc · 模板 · 名称
        let _ = anim::play_line(380, 42, |phase, _tick| {
            let mut s = String::new();
            s.push(' ');
            s.push_str(&ui.star());
            s.push(' ');
            s.push_str(&ui.bold("psqc"));
            s.push_str(&ui.dim(" · "));
            s.push_str(&ui.bold(&plan.template_id));
            s.push(' ');
            s.push_str(&ui.lang(&plan.language));
            s.push(' ');
            s.push_str(&ui.shimmer(&plan.template_name, phase));
            s
        });
        println!();
    } else {
        println!();
        println!(
            " {} {} {} {} {}",
            ui.star(),
            ui.bold("psqc"),
            ui.dim("·"),
            ui.bold(&plan.template_id),
            title_right
                .strip_prefix(&format!("{} ", plan.template_id))
                .unwrap_or("")
        );
    }
    println!(
        "   {} {}",
        ui.dim("目标"),
        ui.path(&plan.root.display().to_string())
    );
    if let CreateSource::Folder { path, .. } = src {
        println!(
            "   {} {}",
            ui.dim("来源"),
            ui.path(&format!("文件夹 {}", path.display()))
        );
    }
    let mut meta = Vec::new();
    if !plan.name.is_ascii() {
        if let Some(slug) = plan.vars.get("slug") {
            meta.push(format!("拼音 {slug}"));
        }
    }
    if plan.language.contains("Java") || plan.language.contains("Kotlin") {
        if let Some(pkg) = plan.vars.get("package") {
            meta.push(format!("包名 {pkg}"));
        }
    } else if let Some(v) = plan.vars.get("snake") {
        meta.push(format!("标识 {v}"));
    }
    if let Some(v) = plan.vars.get("version") {
        meta.push(format!("版本 {v}"));
    }
    if let Some(a) = plan.vars.get("author") {
        let ascii = plan.vars.get("author_ascii").unwrap_or(a);
        if !a.is_ascii() && ascii != a {
            meta.push(format!("作者 {a}（ASCII {ascii}）"));
        } else {
            meta.push(format!("作者 {a}"));
        }
    }
    if !meta.is_empty() {
        println!("   {} {}", ui.dim("参数"), ui.dim(&meta.join("  ·  ")));
    }
    println!("  {}", ui.rule(72));
}

fn paint_tree_line(ui: &Ui, line: &str, is_root: bool) -> String {
    if is_root {
        return ui.accent_bold(line);
    }
    match line.rfind("── ") {
        Some(i) => {
            let cut = i + 3;
            let (prefix, rest) = line.split_at(cut);
            match rest.strip_suffix('/') {
                Some(name) => format!("{}{}{}", ui.dim(prefix), ui.cyan(name), ui.cyan("/")),
                None => format!("{}{}", ui.dim(prefix), rest),
            }
        }
        None => line.to_string(),
    }
}

fn print_tree_block(plan: &scaffold::Plan, ui: &Ui, animate: bool) {
    let node = tree::build(&plan.all_paths());
    let lines = tree::render(&plan.name, &node, 180);
    let styled: Vec<String> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| paint_tree_line(ui, l, i == 0))
        .collect();
    if animate {
        anim::reveal_lines(&styled, 240, true);
    } else {
        for l in styled {
            println!("  {l}");
        }
    }
}

// ---------------------------------------------------------------- ui

fn cmd_ui(
    cfg: &Config,
    defaults: &Defaults,
    args: UiArgs,
    ui: &Ui,
    animate: bool,
    config_source: Option<PathBuf>,
) -> Result<i32> {
    if !std::io::stdout().is_terminal() || !std::io::stdin().is_terminal() {
        bail!("交互界面需要在终端里运行；脚本中请用 psqc new / psqc list / psqc search");
    }
    let cwd = std::env::current_dir()?;
    let base = resolve_base(args.dir, defaults, &cwd);
    // TUI 只借用 Config；导入新模板后需要把配置换成带新模板的副本再重进列表
    let mut cfg = cfg.clone();
    let mut preselect = args.template.clone();
    let mut notice: Option<String> = None;
    loop {
        let outcome = tui::run(
            &cfg,
            defaults,
            preselect.as_deref(),
            base.clone(),
            args.git_init || defaults.git_init,
            config_source.clone(),
            notice.take(),
        )?;
        match outcome {
            tui::UiOutcome::Quit => return Ok(0),
            tui::UiOutcome::Imported {
                template, message, ..
            } => {
                preselect = Some(template.id.clone());
                cfg.templates.push(*template);
                notice = Some(message);
            }
            tui::UiOutcome::Create {
                choice,
                name,
                git,
                options,
            } => {
                let key = match choice {
                    tui::Choice::Template(id) => id,
                    tui::Choice::Folder(p) => p.display().to_string(),
                };
                // 名字已由交互界面确认，不再询问
                let user_given = !name.is_empty();
                let opts = CreateOpts {
                    key,
                    name: Some(name),
                    base: base.clone(),
                    force: false,
                    dry_run: false,
                    git,
                    yes: true,
                    vars: Vec::new(),
                    desc: None,
                    no_smart: false,
                    excludes: Vec::new(),
                    no_tree: false,
                    json: false,
                    run: false,
                    run_all: false,
                    no_run: false,
                    auto_fix: false,
                    wizard: false,
                    options,
                };
                let _ = user_given;
                return do_create(&cfg, defaults, opts, ui, animate);
            }
        }
    }
}

// ---------------------------------------------------------------- list

fn cmd_list(loaded: &config::Loaded, args: ListArgs, ui: &Ui) -> Result<i32> {
    let cfg = &loaded.config;
    let mut items: Vec<&Template> = if let Some(q) = &args.search {
        smart::search(cfg, q).into_iter().map(|h| h.tpl).collect()
    } else {
        cfg.templates.iter().collect()
    };
    items.retain(|t| {
        args.tag
            .as_ref()
            .map(|tag| t.tags.iter().any(|x| x.eq_ignore_ascii_case(tag)))
            .unwrap_or(true)
    });
    items.retain(|t| {
        args.language
            .as_ref()
            .map(|l| t.language.eq_ignore_ascii_case(l))
            .unwrap_or(true)
    });
    if args.search.is_none() {
        items.sort_by(|a, b| a.language.cmp(&b.language).then_with(|| a.id.cmp(&b.id)));
    }

    if args.json {
        let list: Vec<serde_json::Value> = items
            .iter()
            .map(|t| {
                serde_json::json!({
                    "id": t.id,
                    "name": t.display_name(),
                    "language": t.language,
                    "aliases": t.aliases,
                    "tags": t.tags,
                    "files": t.files.len() + t.binary_files.len(),
                    "dirs": t.dirs.len(),
                    "default_name": t.default_name,
                    "requires": t.requires,
                    "description": t.localized_description(),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&list)?);
        return Ok(0);
    }

    if items.is_empty() {
        println!("{}", ui.warn(i18n::t("list.empty")));
        println!("{}", ui.dim(&format!("  {}", i18n::t("list.hint"))));
        return Ok(0);
    }

    if let Some(q) = &args.search {
        println!();
        println!(
            "  {} {}",
            ui.accent_bold(&i18n::tf("search.title", &[("q", q.clone())])),
            ui.dim(&format!(
                "· {}",
                i18n::tf("search.results", &[("n", items.len().to_string())])
            ))
        );
    }

    let id_w = items.iter().map(|t| t.id.len()).max().unwrap_or(10).max(4);
    let lang_w = items
        .iter()
        .map(|t| t.language.len())
        .max()
        .unwrap_or(8)
        .max(6);
    let name_w = items
        .iter()
        .map(|t| ui::display_width(t.display_name()))
        .max()
        .unwrap_or(20)
        .min(48);

    println!();
    println!(
        "  {}  {}  {}  {}",
        ui.accent_bold(&ui::pad("ID", id_w)),
        ui.accent_bold(&ui::pad(i18n::t("list.col_language"), lang_w)),
        ui.accent_bold(&ui::pad(i18n::t("list.col_template"), name_w)),
        ui.accent_bold(i18n::t("list.col_alias"))
    );
    println!("  {}", ui.rule(id_w + lang_w + name_w + 14));
    for t in &items {
        let aliases = if t.aliases.is_empty() {
            String::new()
        } else {
            ui.dim(&t.aliases.join(", "))
        };
        println!(
            "  {}  {}  {}  {}",
            ui.accent(&ui::pad(&t.id, id_w)),
            ui::pad(&t.language, lang_w),
            ui::pad(t.display_name(), name_w),
            aliases
        );
    }
    println!();
    let builtin_n = loaded.builtin_count;
    let user_n = loaded.custom_count;
    println!(
        "  {}",
        ui.dim(&i18n::tf(
            "list.footer",
            &[
                ("n", items.len().to_string()),
                ("b", builtin_n.to_string()),
                ("u", user_n.to_string()),
            ]
        ))
    );
    Ok(0)
}

// ---------------------------------------------------------------- search

fn cmd_search(cfg: &Config, args: SearchArgs, ui: &Ui) -> Result<i32> {
    let query = args.query.join(" ");
    let mut hits = smart::search(cfg, &query);
    let is_empty_query = smart::query_tokens(&query).is_empty();
    if is_empty_query {
        hits.sort_by(|a, b| {
            a.tpl
                .language
                .cmp(&b.tpl.language)
                .then_with(|| a.tpl.id.cmp(&b.tpl.id))
        });
    }
    if let Some(n) = args.limit {
        hits.truncate(n);
    }
    if args.json {
        let arr: Vec<serde_json::Value> = hits
            .iter()
            .map(|h| {
                serde_json::json!({
                    "id": h.tpl.id,
                    "name": h.tpl.display_name(),
                    "language": h.tpl.language,
                    "score": h.score,
                    "reason": h.reason,
                    "tags": h.tpl.tags,
                    "description": h.tpl.localized_description(),
                    "files": h.tpl.files.len() + h.tpl.binary_files.len(),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&arr)?);
        return Ok(0);
    }
    if hits.is_empty() || is_empty_query {
        if is_empty_query && !hits.is_empty() {
            // 停用词被过滤光，等同于无关键词
            for h in hits.iter().take(8) {
                println!(
                    "  {}  {}  {}",
                    ui.accent(&h.tpl.id),
                    ui.dim(&h.tpl.language),
                    h.tpl.display_name()
                );
            }
            println!();
            println!(
                "{}",
                ui.dim(&i18n::tf("search.refine", &[("n", hits.len().to_string())]))
            );
            return Ok(0);
        }
        if !is_empty_query {
            println!(
                "{}",
                ui.warn(&i18n::tf("search.none", &[("q", query.clone())]))
            );
        }
        println!("{}", ui.dim(&format!("  {}", i18n::t("search.suggest"))));
        return Ok(0);
    }
    println!();
    println!(
        "  {} {}",
        ui.accent_bold(&i18n::tf("search.title", &[("q", query.clone())])),
        ui.dim(&format!(
            "· {}",
            i18n::tf("search.results", &[("n", hits.len().to_string())])
        ))
    );
    println!();
    for (i, h) in hits.iter().enumerate() {
        let t = h.tpl;
        println!(
            "  {} {}  {}  {}",
            ui.dim(&format!("{:>2}.", i + 1)),
            ui.accent_bold(&ui::pad(&t.id, 18)),
            ui.lang(&t.language),
            ui.bold(t.display_name())
        );
        let mut line2 = format!(
            "      {}：{}  ·  {}",
            i18n::t("search.match"),
            h.reason,
            i18n::tf(
                "tui.files",
                &[("n", (t.files.len() + t.binary_files.len()).to_string())]
            )
        );
        if !t.tags.is_empty() {
            line2.push_str(&format!(
                "  ·  {} {}",
                i18n::t("tui.tags"),
                t.tags.join(", ")
            ));
        }
        println!("{}", ui.dim(&line2));
        if !t.localized_description().is_empty() {
            println!("      {}", ui::clip(t.localized_description(), 96));
        }
    }
    if hits.len() == 1 {
        println!();
        println!(
            "  {}",
            ui.dim(&format!("直接创建：psqc {} <工程名>", hits[0].tpl.id))
        );
    }
    println!();
    Ok(0)
}

// ---------------------------------------------------------------- info

fn cmd_deps(cfg: &Config, args: cli::DepsArgs, ui: &Ui) -> Result<i32> {
    let mut tools: BTreeSet<String> = BTreeSet::new();
    let mut title = "全部模板依赖".to_string();
    if let Some(key) = &args.template {
        let tpl = smart::resolve(cfg, key)?.tpl.clone();
        title = format!("{} · {}", tpl.display_name(), tpl.id);
        tools.extend(tpl.requires.iter().cloned());
    } else if args.all {
        tools.extend(deps::catalog().all().map(|d| d.tool.clone()));
    } else {
        for t in &cfg.templates {
            tools.extend(t.requires.iter().cloned());
        }
    }

    let mut rows: Vec<serde_json::Value> = Vec::new();
    let mut rendered = Vec::new();
    for tool in &tools {
        let dep = deps::get(tool);
        let installed = probe(tool, probe_args(tool));
        if args.missing && installed.is_some() {
            continue;
        }
        let current = pkg::plan(tool).map(|(m, p)| format!("{} · {}", m.name(), m.command(&p)));
        let summary = dep
            .map(deps::install_summary)
            .unwrap_or_else(|| "未登记".to_string());
        rendered.push((
            tool.clone(),
            dep,
            installed.clone(),
            current.clone(),
            summary.clone(),
        ));
        rows.push(serde_json::json!({
            "tool": tool,
            "name": dep.map(|d| d.name.clone()).unwrap_or_else(|| tool.clone()),
            "version": dep.map(|d| d.version.clone()).unwrap_or_default(),
            "purpose": dep.map(|d| d.purpose.clone()).unwrap_or_default(),
            "url": dep.map(|d| d.url.clone()).unwrap_or_default(),
            "installed": installed,
            "command": current,
            "install": summary,
        }));
    }

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "title": title,
                "count": rows.len(),
                "dependencies": rows,
            }))?
        );
        return Ok(0);
    }

    if args.write {
        let path = std::env::current_dir()?.join("DEPENDENCIES.md");
        let mut md = format!("# 依赖清单 · {title}\n\n");
        md.push_str("> 由 `psqc deps --write` 生成；安装命令按平台列出，任选其一。\n\n");
        md.push_str("| 工具 | 版本 | 用途 | 获取方式 | 官网 |\n| --- | --- | --- | --- | --- |\n");
        for (tool, dep, _, _, summary) in &rendered {
            let (name, ver, purpose, url) = match dep {
                Some(d) => (
                    d.name.clone(),
                    d.version.clone(),
                    d.purpose.clone(),
                    d.url.clone(),
                ),
                None => (tool.clone(), String::new(), String::new(), String::new()),
            };
            md.push_str(&format!(
                "| `{tool}` | {} | {} | {} | {} |\n",
                if ver.is_empty() { "—".into() } else { ver },
                if purpose.is_empty() {
                    "—".into()
                } else {
                    purpose.replace('|', "\\|")
                },
                summary.replace('|', "\\|"),
                if url.is_empty() {
                    "—".into()
                } else {
                    url.clone()
                },
            ));
            let _ = name;
        }
        std::fs::write(&path, md)?;
        println!("  {} {}", ui.ok("已写入"), path.display());
        return Ok(0);
    }

    println!();
    println!(
        "  {}  {}",
        ui.accent_bold(&title),
        ui.dim(&format!("· {} 项", rendered.len()))
    );
    println!("  {}", ui.rule(82));
    if rendered.is_empty() {
        println!("  {}", ui.dim("没有需要额外安装的依赖"));
    }
    for (tool, dep, installed, current, summary) in &rendered {
        let name = dep.map(|d| d.name.as_str()).unwrap_or(tool.as_str());
        let ver = dep.map(|d| d.version.as_str()).unwrap_or("");
        let mark = if installed.is_some() {
            ui.ok("●")
        } else {
            ui.warn("○")
        };
        println!("  {mark} {}  {}", ui::pad(tool, 18), ui.bold(name));
        let mut meta = Vec::new();
        if !ver.is_empty() {
            meta.push(format!("版本 {ver}"));
        }
        if !dep.map(|d| d.purpose.is_empty()).unwrap_or(true) {
            meta.push(dep.unwrap().purpose.clone());
        }
        if let Some(v) = installed {
            meta.push(format!("本机 {v}"));
        } else {
            meta.push("未安装".to_string());
        }
        println!("      {}", ui.dim(&meta.join(" · ")));
        if let Some(cmd) = current {
            println!("      {} {}", ui.dim("安装："), ui.accent(cmd));
        } else {
            println!("      {} {}", ui.dim("安装："), ui.dim(summary));
        }
        if let Some(d) = dep {
            if !d.url.is_empty() {
                println!("      {} {}", ui.dim("官网："), ui.dim(&d.url));
            }
            if !d.manual.is_empty() {
                println!("      {} {}", ui.dim("说明："), ui.dim(&d.manual));
            }
        }
        println!();
    }
    Ok(0)
}

fn cmd_info(cfg: &Config, defaults: &Defaults, key: &str, json: bool, ui: &Ui) -> Result<i32> {
    let cwd = std::env::current_dir()?;
    let mut source_label: Option<String> = None;
    let tpl: Template = if let Some(fp) = is_folder_key(cfg, key, &cwd) {
        let rep = folder::pack_folder(&fp, None, None, false, true, &[])?;
        source_label = Some(format!("文件夹 {}", fp.display()));
        rep.template
    } else {
        smart::resolve(cfg, key)?.tpl.clone()
    };
    let sample_name = default_name_for(&tpl);
    let plan = scaffold::Plan::build(&tpl, &sample_name, Path::new("."), defaults, &[], &[])?;

    let placeholders: BTreeSet<String> = collect_placeholders(&tpl)
        .into_iter()
        .filter(|k| plan.vars.get(k).is_some())
        .collect();

    if json {
        let vars: Vec<serde_json::Value> = placeholders
            .iter()
            .map(|k| {
                serde_json::json!({
                    "key": k,
                    "sample": plan.vars.get(k),
                })
            })
            .collect();
        let dep_rows: Vec<serde_json::Value> = tpl
            .requires
            .iter()
            .map(|tool| match deps::get(tool) {
                Some(d) => serde_json::json!({
                    "tool": tool,
                    "name": d.name,
                    "version": d.version,
                    "purpose": d.purpose,
                    "url": d.url,
                    "install": deps::install_commands(d),
                }),
                None => serde_json::json!({"tool": tool, "name": tool, "url": "", "install": []}),
            })
            .collect();
        let option_rows: Vec<serde_json::Value> = tpl
            .options
            .iter()
            .map(|o| {
                serde_json::json!({
                    "id": o.id,
                    "name": o.display_name(),
                    "description": o.localized_description(),
                    "default": o.default,
                    "requires": o.requires,
                    "notes": o.localized_notes(),
                })
            })
            .collect();
        let out = serde_json::json!({
            "id": tpl.id,
            "name": tpl.display_name(),
            "language": tpl.language,
            "aliases": tpl.aliases,
            "tags": tpl.tags,
            "description": tpl.localized_description(),
            "default_name": tpl.default_name,
            "requires": tpl.requires,
            "dependencies": dep_rows,
            "options": option_rows,
            "file_count": tpl.files.len() + tpl.binary_files.len(),
            "dir_count": tpl.dirs.len(),
            "notes": tpl.localized_notes(),
            "paths": plan.all_paths(),
            "variables": vars,
            "source": source_label,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(0);
    }

    println!();
    println!("  {}  {}", ui.accent_bold(&tpl.id), ui.lang(&tpl.language));
    println!("  {}", ui.bold(tpl.display_name()));
    if let Some(s) = &source_label {
        println!("  {}", ui.dim(&format!("{}：{s}", i18n::t("info.source"))));
    }
    if !tpl.localized_description().is_empty() {
        println!();
        for l in wrap_plain(tpl.localized_description(), 92) {
            println!("  {l}");
        }
    }
    println!();
    let row = |k: &str, v: String, ui: &Ui| {
        if !v.trim().is_empty() {
            println!("  {} {}", ui.dim(&ui::pad(k, 8)), v);
        }
    };
    row(i18n::t("tui.aliases"), tpl.aliases.join(", "), ui);
    row(i18n::t("tui.tags"), tpl.tags.join(", "), ui);
    row(
        i18n::t("tui.default_name"),
        tpl.default_name.clone().unwrap_or_default(),
        ui,
    );
    row(i18n::t("tui.requires"), tpl.requires.join(", "), ui);
    if !tpl.requires.is_empty() {
        println!();
        println!("  {}", ui.accent_bold(i18n::t("info.deps")));
        for tool in &tpl.requires {
            match deps::get(tool) {
                Some(d) => {
                    let mut head = d.name.clone();
                    if !d.version.is_empty() {
                        head.push_str(&format!("  {}", d.version));
                    }
                    println!("   {}  {}", ui.ok("●"), ui.bold(&head));
                    if !d.purpose.is_empty() {
                        println!("      {}", ui.dim(&d.purpose));
                    }
                    println!(
                        "      {} {}",
                        ui.dim("安装："),
                        ui.dim(&deps::install_summary(d))
                    );
                    if !d.url.is_empty() {
                        println!("      {} {}", ui.dim("官网："), ui.dim(&d.url));
                    }
                    if !d.manual.is_empty() {
                        println!("      {} {}", ui.dim("说明："), ui.dim(&d.manual));
                    }
                }
                None => println!(
                    "   {}  {}  {}",
                    ui.warn("○"),
                    ui.bold(tool),
                    ui.dim("未登记获取方式")
                ),
            }
        }
    }
    if !tpl.options.is_empty() {
        println!();
        println!("  {}", ui.accent_bold(i18n::t("info.options")));
        for o in &tpl.options {
            let head = format!("{}  {}", ui.accent(&o.id), ui.bold(o.display_name()));
            let tail = if o.default {
                format!(
                    "  {}",
                    ui.dim(&format!("[{}]", i18n::t("tui.option_default")))
                )
            } else {
                String::new()
            };
            println!("   {}  {head}{tail}", ui.item(""));
            if !o.localized_description().is_empty() {
                println!("      {}", ui.dim(o.localized_description()));
            }
            if !o.requires.is_empty() {
                println!(
                    "      {} {}",
                    ui.dim("需要："),
                    ui.dim(&o.requires.join(", "))
                );
            }
            for n in o.localized_notes() {
                println!("      {} {}", ui.dim("·"), ui.dim(n));
            }
        }
        println!();
        println!(
            "  {}",
            ui.dim(&format!(
                "psqc new {} <名称> --option <ID>   或   --all-options",
                tpl.id
            ))
        );
    }

    row(
        i18n::t("info.scale_label"),
        i18n::tf(
            "info.scale",
            &[
                ("f", (tpl.files.len() + tpl.binary_files.len()).to_string()),
                ("d", tpl.dirs.len().to_string()),
            ],
        ),
        ui,
    );

    println!();
    println!("  {}", ui.accent_bold(i18n::t("info.structure")));
    let node = tree::build(&plan.all_paths());
    for line in tree::render(&sample_name, &node, 200) {
        println!("  {line}");
    }

    if !plan.notes.is_empty() {
        println!();
        println!("  {}", ui.accent_bold(i18n::t("info.notes")));
        for n in &plan.notes {
            println!("   {}", ui.item(n));
        }
    }

    if !placeholders.is_empty() {
        println!();
        println!("  {}", ui.accent_bold(i18n::t("info.vars")));
        for k in &placeholders {
            let sample = plan.vars.get(k).unwrap_or("(未定义)");
            println!(
                "   {}  {}",
                ui::pad(&format!("{{{{{k}}}}}"), 22),
                ui.dim(sample)
            );
        }
    }

    println!();
    println!(
        "  {}",
        ui.dim(&i18n::tf("info.footer", &[("id", tpl.id.clone())]))
    );
    Ok(0)
}

fn wrap_plain(s: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut out = Vec::new();
    for para in s.split('\n') {
        let mut cur = String::new();
        let mut w = 0usize;
        for ch in para.chars() {
            let cw = ui::char_width(ch);
            if w + cw > width {
                out.push(std::mem::take(&mut cur));
                w = 0;
            }
            cur.push(ch);
            w += cw;
        }
        out.push(cur);
    }
    out
}

fn collect_placeholders(tpl: &Template) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let scan = |s: &str, set: &mut BTreeSet<String>| {
        let mut rest = s;
        while let Some(start) = rest.find("{{") {
            let after = &rest[start + 2..];
            match after.find("}}") {
                Some(end) => {
                    let key = after[..end].trim();
                    if !key.is_empty() && !key.contains('\n') {
                        set.insert(key.to_string());
                    }
                    rest = &after[end + 2..];
                }
                None => break,
            }
        }
    };
    for (p, c) in &tpl.files {
        scan(p, &mut set);
        scan(c, &mut set);
    }
    for p in tpl.binary_files.keys() {
        scan(p, &mut set);
    }
    for d in &tpl.dirs {
        scan(d, &mut set);
    }
    for n in tpl.localized_notes() {
        scan(n, &mut set);
    }
    set
}

// ---------------------------------------------------------------- pack

fn cmd_pack(cfg: &Config, loaded: &config::Loaded, args: PackArgs, ui: &Ui) -> Result<i32> {
    let folder_path = {
        let p = args.folder.clone();
        if p.is_absolute() {
            p
        } else {
            std::env::current_dir()?.join(p)
        }
    };
    if !folder_path.is_dir() {
        bail!("文件夹不存在：{}", args.folder.display());
    }
    let report = folder::pack_folder(
        &folder_path,
        args.id.as_deref(),
        args.name.as_deref(),
        args.no_smart,
        args.binary,
        &args.excludes,
    )?;
    let tpl = &report.template;

    // 注册前检查 id 冲突
    let target_user_file = config::user_template_dir().map(|d| {
        let safe: String = tpl
            .id
            .to_ascii_lowercase()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        d.join(format!("{safe}.toml"))
    });
    if args.register {
        if let Some(tf) = &target_user_file {
            let is_registered_here = loaded.user_templates.iter().any(|p| p == tf);
            let exists_other = cfg
                .templates
                .iter()
                .any(|t| t.id.eq_ignore_ascii_case(&tpl.id));
            if tf.exists() && !args.force {
                bail!("用户模板 {} 已存在，如需覆盖请加 --force", tf.display());
            }
            if exists_other && !is_registered_here && !args.force {
                bail!(
                    "模板 id「{}」已被占用（内置模板或配置文件里的模板），请换一个 --id 或加 --force 覆盖",
                    tpl.id
                );
            }
        }
    }

    let header_comment = format!(
        "由 psqc pack 生成 · 来源文件夹：{}\n文本文件支持 {{{{变量}}}} 占位符；binary_files 为 base64 编码",
        folder_path.display()
    );
    let toml_text = folder::template_to_toml(tpl, Some(&header_comment));

    let mut registered_to: Option<PathBuf> = None;
    let mut written_to: Option<PathBuf> = None;

    if let Some(out) = &args.out {
        let p = if out.is_absolute() {
            out.clone()
        } else {
            std::env::current_dir()?.join(out)
        };
        if p.exists() && !args.force {
            bail!("{} 已存在，如需覆盖请加 --force", p.display());
        }
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(&p, &toml_text).with_context(|| format!("写入失败：{}", p.display()))?;
        written_to = Some(p);
    }
    if args.register {
        let p = folder::register_template(tpl, &folder_path.display().to_string())?;
        registered_to = Some(p);
    }

    if args.json {
        let out = serde_json::json!({
            "id": tpl.id,
            "name": tpl.display_name(),
            "language": tpl.language,
            "files": report.file_count,
            "binary_files": report.binary_count,
            "dirs": tpl.dirs.len(),
            "replacements": report.replacements,
            "renamed_paths": report.renamed_paths,
            "smart": report.smart_used,
            "smart_rules": report.smart_desc,
            "skipped": report.skipped,
            "ignored": report.ignored,
            "output": written_to.as_ref().map(|p| p.display().to_string()),
            "registered": registered_to.as_ref().map(|p| p.display().to_string()),
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(0);
    }

    // 既没 --out 也没 --register：纯 TOML 输出到 stdout，统计走 stderr
    if written_to.is_none() && registered_to.is_none() {
        print!("{toml_text}");
        eprintln!();
        eprintln!(
            "  {} {}",
            ui.star(),
            ui.dim(&format!(
                "{} 个文件{} · 已输出 TOML 到标准输出；--register 可注册为模板，-o 可写入文件",
                report.file_count,
                if report.binary_count > 0 {
                    format!("（含 {} 个二进制）", report.binary_count)
                } else {
                    String::new()
                }
            ))
        );
        return Ok(0);
    }

    println!();
    if let Some(p) = &written_to {
        println!(
            "  {} {}",
            ui.ok("已写入模板文件"),
            ui.path(&p.display().to_string())
        );
    }
    if let Some(p) = &registered_to {
        println!("  {} {}", ui.ok("已注册模板"), ui.accent_bold(&tpl.id));
        println!(
            "     {} {}",
            ui.dim("位置"),
            ui.path(&p.display().to_string())
        );
    }
    println!(
        "     {} {} 个文件{} · {} 个空目录 · 约 {:.1} KB",
        ui.dim("规模"),
        report.file_count,
        if report.binary_count > 0 {
            format!("（含 {} 个二进制）", report.binary_count)
        } else {
            String::new()
        },
        tpl.dirs.len(),
        toml_text.len() as f64 / 1024.0
    );
    if report.smart_used {
        println!(
            "     {} {} 处  {}",
            ui.dim("智能替换"),
            report.replacements,
            ui.dim(&report.smart_desc)
        );
        if report.renamed_paths > 0 {
            println!(
                "     {} {} 个路径被重命名",
                ui.dim("路径替换"),
                report.renamed_paths
            );
        }
    } else {
        println!(
            "     {}",
            ui.dim("未启用智能替换（--no-smart / .psqc.toml: smart = false / 文件夹名过于通用）")
        );
    }
    if !report.ignored.is_empty() {
        println!(
            "     {} {} 项  {}",
            ui.dim("已忽略"),
            report.ignored.len(),
            ui.dim(
                &report
                    .ignored
                    .iter()
                    .take(6)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("  ")
            )
        );
    }
    if !report.skipped.is_empty() {
        println!(
            "     {}",
            ui.warn(&format!("跳过 {} 个文件：", report.skipped.len()))
        );
        for s in report.skipped.iter().take(8) {
            println!("       {} {}", ui.dim("·"), s);
        }
        if report.skipped.len() > 8 {
            println!(
                "       {}",
                ui.dim(&format!("… 还有 {} 个", report.skipped.len() - 8))
            );
        }
    }
    println!();
    if registered_to.is_some() {
        println!(
            "  {}",
            ui.dim(&format!(
                "现在可用：psqc {} <工程名>  ·  psqc info {}  ·  psqc ui",
                tpl.id, tpl.id
            ))
        );
    } else {
        println!(
            "  {}",
            ui.dim(&format!(
                "保存为文件后可在配置里引用，或加 --register 直接注册：psqc pack {} --register",
                args.folder.display()
            ))
        );
    }
    Ok(0)
}

// ---------------------------------------------------------------- sync

fn cmd_sync(
    cfg: &Config,
    defaults: &Defaults,
    args: SyncArgs,
    ui: &Ui,
    animate: bool,
) -> Result<i32> {
    let cwd = std::env::current_dir()?;
    let wall = Instant::now();
    let (plan, matched_note): (scaffold::Plan, Option<String>) = if let Some(fp) =
        is_folder_key(cfg, &args.template, &cwd)
    {
        let dir = match &args.dir {
            Some(d) => resolve_base(Some(d.clone()), defaults, &cwd),
            None => cwd.clone(),
        };
        let name = args
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| dir.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| "project".to_string());
        let base = dir
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| cwd.clone());
        let plan = folder::build_folder_plan(&fp, &name, &base, defaults, &[], args.no_smart, &[])?;
        (plan, None)
    } else {
        let r = smart::resolve(cfg, &args.template)?;
        let dir = match &args.dir {
            Some(d) => resolve_base(Some(d.clone()), defaults, &cwd),
            None => cwd.clone(),
        };
        let dir = if dir.is_absolute() {
            dir
        } else {
            cwd.join(dir)
        };
        if !dir.is_dir() {
            bail!("工程目录不存在：{}", dir.display());
        }
        let name = args
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| dir.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| default_name_for(r.tpl));
        let base = dir
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| cwd.clone());
        let plan = scaffold::Plan::build(r.tpl, &name, &base, defaults, &[], &[])?;
        let note = if r.approx {
            Some(format!(
                "「{}」按智能匹配选中了 {}（{}）",
                args.template, r.tpl.id, r.reason
            ))
        } else {
            None
        };
        (plan, note)
    };

    if !args.json {
        println!();
        println!(
            " {} {} {} {}",
            ui.star(),
            ui.bold("psqc sync"),
            ui.dim("·"),
            ui.accent_bold(&plan.template_id)
        );
        println!(
            "   {} {}",
            ui.dim("目录"),
            ui.path(&plan.root.display().to_string())
        );
        if let Some(n) = &matched_note {
            println!("   {}", ui.dim(&format!("· {n}")));
        }
        if args.dry_run {
            println!("   {}", ui.yellow("预演模式：只报告差异，不写入磁盘"));
        }
    }

    let total = plan.total_files();
    let sum = if animate && !args.json && !args.dry_run {
        let min_ms = (420 + (total as u64 * 4).min(260)).min(700);
        let mut prog = anim::Progress::new(ui, total, min_ms, true);
        let res = scaffold::sync(&plan, args.overwrite, args.dry_run, &mut |_t, d, label| {
            prog.advance(
                d,
                if label.is_empty() {
                    "比对完成"
                } else {
                    label
                },
            );
        })?;
        let _ = prog.finish();
        res
    } else {
        scaffold::sync(&plan, args.overwrite, args.dry_run, &mut |_, _, _| {})?
    };

    if args.json {
        let out = serde_json::json!({
            "template": plan.template_id,
            "root": plan.root.display().to_string(),
            "dry_run": args.dry_run,
            "overwrite": args.overwrite,
            "added": sum.added,
            "updated": sum.updated,
            "same": sum.same,
            "differs": sum.differs,
            "dirs_created": sum.created_dirs,
            "added_paths": sum.added_paths,
            "differs_paths": sum.differs_paths,
            "elapsed_ms": sum.elapsed_ms,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(0);
    }

    println!();
    if sum.added == 0 && sum.updated == 0 && sum.differs == 0 && sum.created_dirs == 0 {
        println!(
            "  {} {}",
            ui.ok("工程已是最新，没有缺失文件"),
            ui.dim(&format!(
                "· {} 个文件内容一致 · {:.1}s",
                sum.same,
                wall.elapsed().as_secs_f64()
            ))
        );
        return Ok(0);
    }
    let mut parts = Vec::new();
    if sum.added > 0 {
        parts.push(format!("{} 新增", sum.added));
    }
    if sum.updated > 0 {
        parts.push(format!("{} 覆盖", sum.updated));
    }
    if sum.differs > 0 && !args.overwrite {
        parts.push(format!(
            "{} 内容不同（未覆盖，加 --overwrite）",
            sum.differs
        ));
    }
    if sum.created_dirs > 0 {
        parts.push(format!("{} 个新目录", sum.created_dirs));
    }
    parts.push(format!("{} 个已一致", sum.same));
    println!(
        "  {} {}  {}",
        ui.green("✓"),
        if args.dry_run { "预演：" } else { "" }.to_string() + &parts.join("，"),
        ui.dim(&format!("· {:.1}s", wall.elapsed().as_secs_f64()))
    );
    if !sum.added_paths.is_empty() {
        println!();
        println!(
            "  {}",
            ui.accent_bold(if args.dry_run {
                "将新增"
            } else {
                "已新增"
            })
        );
        for p in sum.added_paths.iter().take(40) {
            println!("   {} {}", ui.green("+"), p);
        }
        if sum.added_paths.len() > 40 {
            println!(
                "   {}",
                ui.dim(&format!("… 还有 {} 个", sum.added_paths.len() - 40))
            );
        }
    }
    if !sum.differs_paths.is_empty() && !args.overwrite {
        println!();
        println!("  {}", ui.accent_bold("内容不同（保留原文件）"));
        for p in sum.differs_paths.iter().take(20) {
            println!("   {} {}", ui.yellow("~"), p);
        }
        if sum.differs_paths.len() > 20 {
            println!(
                "   {}",
                ui.dim(&format!("… 还有 {} 个", sum.differs_paths.len() - 20))
            );
        }
    }
    println!();
    Ok(0)
}

// ---------------------------------------------------------------- history / undo

fn cmd_history(args: HistoryArgs, ui: &Ui) -> Result<i32> {
    if args.clear {
        history::save(&[])?;
        println!("{}", ui.ok("已清空生成历史"));
        return Ok(0);
    }
    let list = history::load();
    if args.json {
        let n = list.len();
        let start = n.saturating_sub(args.limit);
        println!("{}", serde_json::to_string_pretty(&list[start..])?);
        return Ok(0);
    }
    if list.is_empty() {
        println!("{}", ui.warn("还没有生成记录"));
        return Ok(0);
    }
    let n = list.len();
    let start = n.saturating_sub(args.limit);
    println!();
    println!("  {}", ui.accent_bold("生成历史"));
    println!("  {}", ui.rule(84));
    for e in &list[start..] {
        println!(
            "  {}  {}  {}  {}",
            ui.dim(&e.time),
            ui.accent(&ui::pad(&e.template, 16)),
            ui::pad(&e.name, 18),
            ui.dim(&format!("{} 个文件", e.files.len()))
        );
        println!("      {}", ui.dim(&e.path));
    }
    println!();
    println!(
        "  {}",
        ui.dim(&format!(
            "显示最近 {} / {} 条 · 撤销最近一次：psqc undo · 清空：psqc history --clear",
            n - start,
            n
        ))
    );
    Ok(0)
}

fn cmd_undo(args: UndoArgs, ui: &Ui) -> Result<i32> {
    let list = history::load();
    let Some(entry) = list.last().cloned() else {
        println!("{}", ui.warn("没有可撤销的生成记录"));
        return Ok(0);
    };
    let root = PathBuf::from(&entry.path);
    let existing: Vec<&String> = entry
        .files
        .iter()
        .filter(|f| root.join(f).is_file())
        .collect();
    println!();
    println!(
        " {} {} {}",
        ui.star(),
        ui.bold("psqc undo"),
        ui.dim(&format!("· {} · {}", entry.time, entry.template))
    );
    println!(
        "   {} {}",
        ui.dim("工程"),
        ui.path(&root.display().to_string())
    );
    println!(
        "   {} {} 个由 psqc 创建且仍存在的文件会被删除；用户后来新增的文件与目录一律保留",
        ui.dim("说明"),
        existing.len()
    );
    if existing.is_empty() {
        println!("\n  {}", ui.dim("（记录中的文件都已被删除，仅清理空目录）"));
    } else {
        println!();
        for f in existing.iter().take(30) {
            println!("   {} {}", ui.red("-"), root.join(f).display());
        }
        if existing.len() > 30 {
            println!(
                "   {}",
                ui.dim(&format!("… 还有 {} 个", existing.len() - 30))
            );
        }
    }
    println!();
    if args.dry_run {
        println!("  {}", ui.yellow("预演模式：未删除任何文件"));
        return Ok(0);
    }
    if !args.yes {
        if !std::io::stdin().is_terminal() {
            bail!("非交互环境撤销需要加 --yes");
        }
        print!("{} {}", ui.accent("❯"), ui.bold("确认撤销？[y/N]"));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        let v = line.trim().to_ascii_lowercase();
        if v != "y" && v != "yes" && v != "是" {
            println!("{}", ui.dim("已取消"));
            return Ok(0);
        }
    }
    let rep = history::undo_entry(&entry);
    history::pop_last()?;
    println!(
        "  {} {}",
        ui.ok(&format!(
            "已撤销：删除 {} 个文件，清理 {} 个空目录",
            rep.removed_files, rep.removed_dirs
        )),
        if rep.removed_root {
            ui.dim("· 工程目录已整体移除")
        } else {
            ui.dim("· 工程目录里还有用户内容，已保留")
        }
    );
    if rep.kept_files > 0 {
        println!(
            "  {}",
            ui.warn(&format!(
                "{} 个文件删除失败或路径异常，已保留",
                rep.kept_files
            ))
        );
    }
    Ok(0)
}

// ---------------------------------------------------------------- doctor

struct ToolDef {
    cmd: &'static str,
    label: &'static str,
}

const TOOLS: &[ToolDef] = &[
    ToolDef {
        cmd: "git",
        label: "Git",
    },
    ToolDef {
        cmd: "cargo",
        label: "Rust / Cargo",
    },
    ToolDef {
        cmd: "rustc",
        label: "Rust 编译器",
    },
    ToolDef {
        cmd: "node",
        label: "Node.js",
    },
    ToolDef {
        cmd: "npm",
        label: "npm",
    },
    ToolDef {
        cmd: "pnpm",
        label: "pnpm",
    },
    ToolDef {
        cmd: "bun",
        label: "Bun",
    },
    ToolDef {
        cmd: "deno",
        label: "Deno",
    },
    ToolDef {
        cmd: "java",
        label: "Java",
    },
    ToolDef {
        cmd: "mvn",
        label: "Maven",
    },
    ToolDef {
        cmd: "gradle",
        label: "Gradle",
    },
    ToolDef {
        cmd: "python",
        label: "Python",
    },
    ToolDef {
        cmd: "pip",
        label: "pip",
    },
    ToolDef {
        cmd: "uv",
        label: "uv",
    },
    ToolDef {
        cmd: "go",
        label: "Go",
    },
    ToolDef {
        cmd: "cmake",
        label: "CMake",
    },
    ToolDef {
        cmd: "gcc",
        label: "GCC",
    },
    ToolDef {
        cmd: "g++",
        label: "G++",
    },
    ToolDef {
        cmd: "dotnet",
        label: ".NET SDK",
    },
    ToolDef {
        cmd: "ruby",
        label: "Ruby",
    },
    ToolDef {
        cmd: "php",
        label: "PHP",
    },
    ToolDef {
        cmd: "composer",
        label: "Composer",
    },
    ToolDef {
        cmd: "flutter",
        label: "Flutter",
    },
    ToolDef {
        cmd: "dart",
        label: "Dart",
    },
    ToolDef {
        cmd: "swift",
        label: "Swift",
    },
    ToolDef {
        cmd: "elixir",
        label: "Elixir",
    },
    ToolDef {
        cmd: "zig",
        label: "Zig",
    },
    ToolDef {
        cmd: "nim",
        label: "Nim",
    },
    ToolDef {
        cmd: "lua",
        label: "Lua",
    },
    ToolDef {
        cmd: "docker",
        label: "Docker",
    },
    ToolDef {
        cmd: "kubectl",
        label: "kubectl",
    },
    ToolDef {
        cmd: "helm",
        label: "Helm",
    },
    ToolDef {
        cmd: "terraform",
        label: "Terraform",
    },
    ToolDef {
        cmd: "ansible-playbook",
        label: "Ansible",
    },
    ToolDef {
        cmd: "Rscript",
        label: "R",
    },
];

fn probe_args(cmd: &str) -> &'static [&'static str] {
    match cmd {
        "java" => &["-version"],
        "mvn" => &["-v"],
        "gradle" => &["-v"],
        "go" => &["version"],
        "zig" => &["version"],
        "lua" => &["-v"],
        "helm" => &["version", "--short"],
        _ => &["--version"],
    }
}

fn cmd_doctor(cfg: &Config, json: bool, fix: bool, ui: &Ui) -> Result<i32> {
    let mut ready: Vec<(String, String)> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    let mut tool_rows: Vec<(String, String, Option<String>)> = Vec::new();
    for t in TOOLS {
        match probe(t.cmd, probe_args(t.cmd)) {
            Some(v) => {
                ready.push((t.cmd.to_string(), v.clone()));
                tool_rows.push((t.cmd.to_string(), t.label.to_string(), Some(v)));
            }
            None => {
                missing.push(t.cmd.to_string());
                tool_rows.push((t.cmd.to_string(), t.label.to_string(), None));
            }
        }
    }
    let ready_set: Vec<&str> = ready.iter().map(|(c, _)| c.as_str()).collect();
    let mut ok = 0usize;
    let mut tpl_rows: Vec<(String, Vec<String>)> = Vec::new();
    for t in &cfg.templates {
        let miss: Vec<String> = t
            .requires
            .iter()
            .filter(|r| !ready_set.iter().any(|x| x.eq_ignore_ascii_case(r)))
            .cloned()
            .collect();
        if miss.is_empty() {
            ok += 1;
        }
        tpl_rows.push((t.id.clone(), miss));
    }

    if json {
        let tools: Vec<serde_json::Value> = tool_rows
            .iter()
            .map(|(cmd, label, ver)| {
                serde_json::json!({"command": cmd, "label": label, "ok": ver.is_some(), "version": ver})
            })
            .collect();
        let templates: Vec<serde_json::Value> = tpl_rows
            .iter()
            .map(|(id, miss)| serde_json::json!({"id": id, "ready": miss.is_empty(), "missing": miss}))
            .collect();
        let out = serde_json::json!({
            "tools": tools,
            "templates": templates,
            "ready_templates": ok,
            "total_templates": cfg.templates.len(),
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(0);
    }

    println!();
    println!(" {} {}", ui.star(), ui.bold("工具链检查"));
    println!("  {}", ui.rule(80));
    println!(
        "  {} {}",
        ui.dim("包管理器："),
        ui.accent(&pkg::describe_managers())
    );
    for (cmd, label, ver) in &tool_rows {
        match ver {
            Some(v) => println!(
                "  {}  {}  {}",
                ui.ok(&ui::pad(label, 14)),
                ui.dim(&format!("{cmd:<16}")),
                ui.dim(&ui::clip(v, 56))
            ),
            None => println!(
                "  {}  {}  {}",
                ui.err(&ui::pad(label, 14)),
                ui.dim(&format!("{cmd:<16}")),
                ui.dim("未检测到")
            ),
        }
    }

    println!();
    println!(
        "  {} {}",
        ui.accent_bold("模板可用性"),
        ui.dim(&format!(
            "· {ok} / {} 个模板当前环境可直接生成",
            cfg.templates.len()
        ))
    );
    let mut missing_map: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (id, miss) in &tpl_rows {
        for m in miss {
            missing_map.entry(m.clone()).or_default().push(id.clone());
        }
    }
    if !missing_map.is_empty() {
        for (tool, tpls) in &missing_map {
            let show: Vec<&str> = tpls.iter().take(8).map(|s| s.as_str()).collect();
            let more = if tpls.len() > 8 {
                format!(" 等 {} 个", tpls.len())
            } else {
                String::new()
            };
            println!(
                "  {}",
                ui.warn(&format!("缺 {tool}：{}{}", show.join(", "), more))
            );
            if let Some(d) = deps::get(tool) {
                println!(
                    "      {} {}",
                    ui.dim("获取："),
                    ui.dim(&deps::install_summary(d))
                );
                if !d.url.is_empty() {
                    println!("      {} {}", ui.dim("官网："), ui.dim(&d.url));
                }
            }
        }
    }
    println!();

    if fix && !json {
        let rules = runner::load_rules();
        let cwd = std::env::current_dir()?;
        let mut done = 0usize;
        for tool in &missing {
            if runner::install_tool(tool, &rules, &cwd, ui) {
                done += 1;
            }
        }
        println!();
        if done == 0 {
            println!(
                "  {}",
                ui.dim("没有可自动安装的工具（或都失败了）；上面的安装页地址可以手动装")
            );
        } else {
            println!(
                "  {}",
                ui.ok(&format!(
                    "已安装 {done} 个工具；新装的工具需要重开终端才能进 PATH"
                ))
            );
        }
        println!();
    }
    Ok(0)
}

fn probe(cmd: &str, args: &[&str]) -> Option<String> {
    #[cfg(windows)]
    let output = {
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").arg(cmd).args(args);
        c.output().ok()?
    };
    #[cfg(not(windows))]
    let output = std::process::Command::new(cmd).args(args).output().ok()?;

    let text = if output.status.success() {
        if output.stdout.iter().any(|b| !b.is_ascii_whitespace()) {
            String::from_utf8_lossy(&output.stdout).to_string()
        } else {
            String::from_utf8_lossy(&output.stderr).to_string()
        }
    } else {
        return None;
    };
    let line = text.lines().map(|l| l.trim()).find(|l| !l.is_empty())?;
    Some(line.to_string())
}

fn missing_tools(requires: &[String]) -> Vec<String> {
    requires
        .iter()
        .filter(|r| probe(r, probe_args(r)).is_none())
        .cloned()
        .collect()
}

// ---------------------------------------------------------------- config

fn cmd_lang(loaded: &config::Loaded, args: cli::LangArgs, ui: &Ui) -> Result<i32> {
    let codes: Vec<&str> = i18n::Lang::ALL.iter().map(|l| l.code()).collect();

    let Some(code) = args.code else {
        let cur = i18n::current();
        if args.json {
            let list: Vec<_> = i18n::Lang::ALL
                .iter()
                .map(|l| {
                    serde_json::json!({
                        "code": l.code(),
                        "name": l.native(),
                        "current": *l == cur,
                    })
                })
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "current": cur.code(),
                    "languages": list,
                }))?
            );
            return Ok(0);
        }
        println!(
            "{}",
            ui.accent_bold(&i18n::tf(
                "lang.current",
                &[
                    ("name", cur.native().to_string()),
                    ("code", cur.code().to_string())
                ]
            ))
        );
        println!("{}", ui.dim(i18n::t("lang.available")));
        for l in i18n::Lang::ALL {
            let mark = if l == cur { "●" } else { "○" };
            println!("  {mark} {:<4} {}", l.code(), l.native());
        }
        println!();
        println!("{}", ui.dim(i18n::t("lang.hint")));
        return Ok(0);
    };

    let Some(lang) = i18n::parse(&code) else {
        bail!(
            "{}",
            i18n::tf(
                "lang.unknown",
                &[("code", code.clone()), ("list", codes.join(" / ")),]
            )
        );
    };

    i18n::set(lang);
    if args.temp {
        println!(
            "{}",
            ui.ok(&i18n::tf(
                "lang.current",
                &[
                    ("name", lang.native().to_string()),
                    ("code", lang.code().to_string())
                ]
            ))
        );
        return Ok(0);
    }

    let path = config::set_language(lang.code(), loaded.source.as_deref())?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "language": lang.code(),
                "name": lang.native(),
                "config": path.display().to_string(),
            }))?
        );
    } else {
        println!(
            "{}",
            ui.ok(&i18n::tf(
                "lang.set",
                &[
                    ("name", lang.native().to_string()),
                    ("code", lang.code().to_string()),
                    ("path", path.display().to_string()),
                ]
            ))
        );
    }
    Ok(0)
}

fn cmd_config(cfg: &Config, loaded: &config::Loaded, action: ConfigCmd, ui: &Ui) -> Result<i32> {
    match action {
        ConfigCmd::Show => {
            match &loaded.user {
                Some(user) => {
                    println!("{}", toml::to_string_pretty(user)?);
                }
                None => {
                    println!("{}", ui.warn("没有找到外部配置文件，当前使用内置默认设置"));
                    let c = Config {
                        settings: cfg.settings.clone(),
                        ..Default::default()
                    };
                    println!("{}", toml::to_string_pretty(&c)?);
                }
            }
            Ok(0)
        }
        ConfigCmd::Path => {
            println!("{}", ui.accent_bold("配置文件查找顺序"));
            let mut lines = vec![
                "1. --config <FILE>".to_string(),
                "2. 环境变量 PSQC_CONFIG".to_string(),
            ];
            if let Some(dir) = config::config_dir() {
                lines.push(format!("3. {}", dir.join("psqc.toml").display()));
            }
            lines.push(format!(
                "4. {}",
                std::env::current_dir()?.join("psqc.toml").display()
            ));
            for l in lines {
                println!("  {l}");
            }
            println!();
            match &loaded.source {
                Some(p) => println!("{}", ui.ok(&format!("当前生效：{}", p.display()))),
                None => println!("{}", ui.warn("当前生效：内置默认配置")),
            }
            println!(
                "  {}",
                ui.dim(&format!("已加载 {} 个模板", cfg.templates.len()))
            );
            Ok(0)
        }
        ConfigCmd::Dir => {
            println!("{}", ui.accent_bold("用户模板目录"));
            match config::user_template_dir() {
                Some(dir) => {
                    println!("  {}", ui.path(&dir.display().to_string()));
                    println!(
                        "  {}",
                        ui.dim("环境变量 PSQC_TEMPLATES_DIR 可覆盖；每个 .toml 可包含一个或多个 [[template]]")
                    );
                    if loaded.user_templates.is_empty() {
                        println!();
                        println!(
                            "  {}",
                            ui.dim(
                                "（还没有注册的自定义模板，用 psqc pack <文件夹> --register 添加）"
                            )
                        );
                    } else {
                        println!();
                        for p in &loaded.user_templates {
                            println!("  {} {}", ui.green("•"), p.display());
                        }
                    }
                }
                None => println!("  {}", ui.warn("无法确定用户模板目录")),
            }
            Ok(0)
        }
        ConfigCmd::Init { path, force } => {
            let path = path.unwrap_or_else(|| PathBuf::from("psqc.toml"));
            if path.exists() && !force {
                bail!("{} 已存在，如需覆盖请加 --force", path.display());
            }
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            std::fs::write(&path, config::starter_config())
                .with_context(|| format!("写入失败：{}", path.display()))?;
            println!("{}", ui.ok(&format!("已写入 {}", path.display())));
            Ok(0)
        }
    }
}

fn cmd_export(cfg: &Config, out: Option<PathBuf>, force: bool, ui: &Ui) -> Result<i32> {
    let mut text = String::new();
    text.push_str("# psqc 配置文件（由 `psqc export` 生成）\n");
    text.push_str("# 放在当前目录或 %APPDATA%\\psqc\\psqc.toml 即可生效\n");
    text.push_str("# 同名 id 的模板会覆盖发行版模板；新增 id 即为扩展模板\n\n");
    text.push_str("[settings]\n");
    let d = Defaults::from(&cfg.settings);
    text.push_str(&format!("author = {}\n", toml_str(&d.author)));
    text.push_str(&format!("email = {}\n", toml_str(&d.email)));
    text.push_str(&format!("license = {}\n", toml_str(&d.license)));
    text.push_str(&format!("group = {}\n", toml_str(&d.group)));
    text.push_str(&format!("version = {}\n", toml_str(&d.version)));
    text.push_str(&format!("git_init = {}\n", d.git_init));
    text.push_str(&format!("gitkeep = {}\n", d.gitkeep));
    text.push('\n');

    // 模板已全部来自外部 TOML；这里导出合并后的最终结果，方便打包或备份。
    for t in &cfg.templates {
        text.push_str("[[template]]\n");
        text.push_str(&toml::to_string_pretty(t)?);
        text.push('\n');
    }

    match out {
        Some(p) => {
            if p.exists() && !force {
                bail!("{} 已存在，如需覆盖请加 --force", p.display());
            }
            std::fs::write(&p, text).with_context(|| format!("写入失败：{}", p.display()))?;
            println!("{}", ui.ok(&format!("已导出 {}", p.display())));
        }
        None => print!("{text}"),
    }
    Ok(0)
}

fn toml_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

// ---------------------------------------------------------------- help

fn print_help(ui: &Ui, cfg: &Config) -> Result<()> {
    let mut cmd = Cli::command();
    cmd.print_help()?;
    println!();
    println!("{}", ui.accent_bold(i18n::t("help.templates")));
    let mut by_lang: std::collections::BTreeMap<&str, Vec<&Template>> = Default::default();
    for t in &cfg.templates {
        by_lang.entry(t.language.as_str()).or_default().push(t);
    }
    for (lang, mut list) in by_lang {
        list.sort_by(|a, b| a.id.cmp(&b.id));
        let ids: Vec<String> = list
            .iter()
            .map(|t| {
                if t.aliases.is_empty() {
                    t.id.clone()
                } else {
                    format!("{}({})", t.id, t.aliases[0])
                }
            })
            .collect();
        println!("  {} {}", ui.lang(lang), ui.dim(&ids.join("  ")));
    }
    println!();
    println!("{}", ui.dim(i18n::t("help.examples")));
    Ok(())
}
