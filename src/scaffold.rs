//! 生成计划与落盘（文本 / 二进制 / 从文件夹直接复制）

use crate::model::{Defaults, Template};
use crate::shortcuts;
use crate::vars::Vars;
use anyhow::{bail, Context, Result};
use base64::Engine as _;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

pub struct Plan {
    pub template_id: String,
    pub template_name: String,
    pub language: String,
    pub name: String,
    pub root: PathBuf,
    pub dirs: Vec<String>,
    /// 渲染后的文本文件
    pub files: Vec<(String, String)>,
    /// 解码后的二进制文件（来自模板 binary_files）
    pub binary_files: Vec<(String, Vec<u8>)>,
    /// 直接从源文件夹复制的原始文件（文件夹即模板）
    pub copy_files: Vec<(String, PathBuf)>,
    pub notes: Vec<String>,
    pub vars: Vars,
    pub warnings: Vec<String>,
    /// 空目录是否写 .gitkeep
    pub gitkeep: bool,
}

#[derive(Debug, Default)]
pub struct Summary {
    pub created_files: usize,
    pub updated_files: usize,
    pub skipped_files: usize,
    pub created_dirs: usize,
    pub gitkeep: usize,
    pub elapsed_ms: u128,
    /// 本次新建的文件（相对路径），用于历史记录与安全撤销
    pub created_paths: Vec<String>,
}

#[derive(Debug, Default)]
pub struct SyncSummary {
    pub added: usize,
    pub updated: usize,
    pub same: usize,
    pub differs: usize,
    pub created_dirs: usize,
    pub added_paths: Vec<String>,
    pub differs_paths: Vec<String>,
    pub elapsed_ms: u128,
}

/// 解析要应用的选项：
/// * 空 → 只启用 `default = true`
/// * `all` → 全部；`none` → 一个都不启用
/// * 其余按 id / name 精确匹配（忽略大小写）
pub fn resolve_options<'a>(
    tpl: &'a Template,
    selected: &[String],
) -> Result<Vec<&'a crate::model::TemplateOption>> {
    if selected.is_empty() {
        return Ok(tpl.options.iter().filter(|o| o.default).collect());
    }
    if selected.iter().any(|s| s.eq_ignore_ascii_case("none")) {
        return Ok(Vec::new());
    }
    if selected.iter().any(|s| s.eq_ignore_ascii_case("all")) {
        return Ok(tpl.options.iter().collect());
    }
    let mut out: Vec<&crate::model::TemplateOption> = Vec::new();
    for id in selected {
        let opt = tpl
            .option(id)
            .or_else(|| {
                tpl.options
                    .iter()
                    .find(|o| o.display_name().eq_ignore_ascii_case(id))
            })
            .with_context(|| format!("模板 {} 没有可选项 {id}", tpl.id))?;
        if !out.iter().any(|o| o.id == opt.id) {
            out.push(opt);
        }
    }
    Ok(out)
}

impl Plan {
    pub fn build(
        tpl: &Template,
        name: &str,
        base_dir: &Path,
        defaults: &Defaults,
        extra: &[(String, String)],
        selected: &[String],
    ) -> Result<Self> {
        if name.contains('/') || name.contains('\\') {
            bail!("工程名不能包含路径分隔符：{name}");
        }
        let vars = Vars::build(name, tpl, defaults, extra)?;
        let mut unknown = BTreeSet::new();
        let chosen = resolve_options(tpl, selected)?;

        let mut dirs = Vec::new();
        for d in &tpl.dirs {
            let rendered = vars.render(d, &mut unknown);
            dirs.push(
                normalize_rel(&rendered)
                    .with_context(|| format!("模板 {} 的目录项非法", tpl.id))?,
            );
        }

        let mut files = Vec::new();
        for (path, body) in &tpl.files {
            let rp = vars.render(path, &mut unknown);
            let rel = normalize_rel(&rp)
                .with_context(|| format!("模板 {} 的文件路径 {} 非法", tpl.id, path))?;
            let content = vars.render(body, &mut unknown);
            files.push((rel, content));
        }

        // 可选扩展：额外目录 / 文件 / 片段
        for opt in &chosen {
            for d in &opt.dirs {
                let rp = vars.render(d, &mut unknown);
                dirs.push(
                    normalize_rel(&rp)
                        .with_context(|| format!("模板 {} 选项 {} 的目录项非法", tpl.id, opt.id))?,
                );
            }
            for (path, body) in &opt.files {
                let rp = vars.render(path, &mut unknown);
                let rel = normalize_rel(&rp).with_context(|| {
                    format!("模板 {} 选项 {} 的文件路径 {} 非法", tpl.id, opt.id, path)
                })?;
                if files.iter().any(|(p, _)| p == &rel) {
                    bail!("模板 {} 的选项 {} 试图重复添加文件 {rel}", tpl.id, opt.id);
                }
                files.push((rel, vars.render(body, &mut unknown)));
            }
            for (path, patch) in &opt.append {
                let rp = vars.render(path, &mut unknown);
                let rel = normalize_rel(&rp).with_context(|| {
                    format!("模板 {} 选项 {} 的插入路径 {} 非法", tpl.id, opt.id, path)
                })?;
                let Some((_, body)) = files.iter_mut().find(|(p, _)| p == &rel) else {
                    bail!(
                        "模板 {} 的选项 {} 要往 {rel} 插入内容，但模板没有这个文件",
                        tpl.id,
                        opt.id
                    );
                };
                let snippet = vars.render(&patch.content, &mut unknown);
                let marker = vars.render(&patch.marker, &mut unknown);
                if !marker.trim().is_empty() && body.contains(&marker) {
                    *body = body.replacen(&marker, &format!("{marker}\n{snippet}"), 1);
                } else {
                    if !body.ends_with('\n') {
                        body.push('\n');
                    }
                    body.push_str(&snippet);
                    if !body.ends_with('\n') {
                        body.push('\n');
                    }
                }
            }
        }

        let mut binary_files = Vec::new();
        for (path, b64) in &tpl.binary_files {
            let rp = vars.render(path, &mut unknown);
            let rel = normalize_rel(&rp)
                .with_context(|| format!("模板 {} 的二进制路径 {} 非法", tpl.id, path))?;
            let data = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .with_context(|| {
                    format!("模板 {} 的二进制文件 {} 不是合法 base64", tpl.id, path)
                })?;
            binary_files.push((rel, data));
        }

        if files.is_empty() && dirs.is_empty() && binary_files.is_empty() {
            bail!("模板 {} 没有定义任何文件或目录", tpl.id);
        }
        // 同一个路径既当目录又当文件时直接报错
        let file_paths: Vec<&String> = files
            .iter()
            .map(|(p, _)| p)
            .chain(binary_files.iter().map(|(p, _)| p))
            .collect();
        for f in &file_paths {
            if dirs.iter().any(|d| d == *f) {
                bail!("模板 {} 中路径 {f} 同时被声明为文件和目录", tpl.id);
            }
        }
        for i in 0..file_paths.len() {
            for j in (i + 1)..file_paths.len() {
                if file_paths[i] == file_paths[j] {
                    bail!("模板 {} 中文件路径重复：{}", tpl.id, file_paths[i]);
                }
            }
        }

        let mut warnings = Vec::new();
        // 只对「像本工具变量但拼错」的占位符告警；
        // Jinja / Django 的 {{ title }} 之类原样保留，不打扰。
        for k in &unknown {
            if let Some(hit) = vars.suggest(k) {
                warnings.push(format!(
                    "占位符 {} 没有定义，是否想用 {}？",
                    place(k),
                    place(hit)
                ));
            }
        }

        let notes: Vec<String> = tpl
            .localized_notes()
            .iter()
            .map(|n| vars.render(n, &mut BTreeSet::new()))
            .chain(chosen.iter().flat_map(|o| {
                o.localized_notes()
                    .iter()
                    .map(|n| vars.render(n, &mut BTreeSet::new()))
            }))
            .collect();

        // 生成跨平台快捷脚本；模板自带的同名脚本优先，不覆盖。
        for (path, content) in shortcuts::generate(&tpl.id, &notes, &files) {
            if !dirs.iter().any(|d| d == &path) && !binary_files.iter().any(|(p, _)| p == &path) {
                files.push((path, content));
            }
        }

        Ok(Self {
            template_id: tpl.id.clone(),
            template_name: tpl.display_name().to_string(),
            language: tpl.language.clone(),
            name: name.trim().to_string(),
            root: base_dir.join(name.trim()),
            dirs,
            files,
            binary_files,
            copy_files: Vec::new(),
            notes,
            vars,
            warnings,
            gitkeep: defaults.gitkeep,
        })
    }

    /// 供预览使用的全部相对路径
    pub fn all_paths(&self) -> Vec<String> {
        let mut v: Vec<String> = self.dirs.clone();
        v.extend(self.files.iter().map(|(p, _)| p.clone()));
        v.extend(self.binary_files.iter().map(|(p, _)| p.clone()));
        v.extend(self.copy_files.iter().map(|(p, _)| p.clone()));
        v.sort();
        v.dedup();
        v
    }

    pub fn total_files(&self) -> usize {
        self.files.len() + self.binary_files.len() + self.copy_files.len()
    }
}

/// 格式化成 {{key}}
fn place(key: &str) -> String {
    format!("{{{{{key}}}}}")
}

/// 规范化模板里的相对路径：统一斜杠，禁止绝对路径与 ..
pub fn normalize_rel(raw: &str) -> Result<String> {
    let s = raw.trim().replace('\\', "/");
    if s.is_empty() {
        bail!("路径为空");
    }
    if s.starts_with('/') {
        bail!("不允许绝对路径：{raw}");
    }
    // 在任何平台上都拒绝盘符（C:/x）与 NTFS 数据流（a.txt:stream）：
    // Unix 上冒号虽然合法，但跨平台模板里出现基本都不是本意
    if s.contains(':') {
        bail!("路径中不允许出现冒号（盘符 / 数据流）：{raw}");
    }
    let p = Path::new(&s);
    for c in p.components() {
        match c {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("路径中不允许出现 .. 或盘符：{raw}")
            }
            _ => {}
        }
    }
    let mut out = String::new();
    for c in p.components() {
        if let Component::Normal(seg) = c {
            if !out.is_empty() {
                out.push('/');
            }
            out.push_str(&seg.to_string_lossy());
        }
    }
    if out.is_empty() {
        bail!("路径为空：{raw}");
    }
    Ok(out)
}

pub fn execute(plan: &Plan, force: bool, dry_run: bool) -> Result<Summary> {
    execute_with(plan, force, dry_run, &mut |_, _, _| {})
}

/// 落盘；cb(总数, 已完成, 当前文件) 用于进度条
pub fn execute_with(
    plan: &Plan,
    force: bool,
    dry_run: bool,
    cb: &mut dyn FnMut(usize, usize, &str),
) -> Result<Summary> {
    let started = std::time::Instant::now();
    let mut summary = Summary::default();

    if plan.root.exists() {
        if !plan.root.is_dir() {
            bail!("目标路径已存在且不是目录：{}", plan.root.display());
        }
        let non_empty = std::fs::read_dir(&plan.root)
            .with_context(|| format!("读取目标目录失败：{}", plan.root.display()))?
            .next()
            .is_some();
        if non_empty && !force {
            bail!(
                "目标目录非空：{}\n      如需就地覆盖同名文件，请追加 --force；或换一个工程名",
                plan.root.display()
            );
        }
    }

    if dry_run {
        summary.elapsed_ms = started.elapsed().as_millis();
        return Ok(summary);
    }

    std::fs::create_dir_all(&plan.root)
        .with_context(|| format!("创建目录失败：{}", plan.root.display()))?;

    for d in &plan.dirs {
        let p = plan.root.join(d);
        if !p.exists() {
            std::fs::create_dir_all(&p)
                .with_context(|| format!("创建目录失败：{}", p.display()))?;
            summary.created_dirs += 1;
        }
    }

    let total = plan.total_files();
    let mut done = 0usize;

    for (rel, content) in &plan.files {
        cb(total, done, rel);
        let p = plan.root.join(rel);
        ensure_parent(&p, &mut summary)?;
        if p.exists() {
            let old = std::fs::read(&p).unwrap_or_default();
            if old == content.as_bytes() {
                summary.skipped_files += 1;
            } else {
                std::fs::write(&p, content)
                    .with_context(|| format!("写入失败：{}", p.display()))?;
                mark_script_executable(&p);
                summary.updated_files += 1;
            }
        } else {
            std::fs::write(&p, content).with_context(|| format!("写入失败：{}", p.display()))?;
            mark_script_executable(&p);
            summary.created_files += 1;
            summary.created_paths.push(rel.clone());
        }
        done += 1;
    }

    for (rel, data) in &plan.binary_files {
        cb(total, done, rel);
        let p = plan.root.join(rel);
        ensure_parent(&p, &mut summary)?;
        if p.exists() {
            let old = std::fs::read(&p).unwrap_or_default();
            if old == *data {
                summary.skipped_files += 1;
            } else {
                std::fs::write(&p, data).with_context(|| format!("写入失败：{}", p.display()))?;
                summary.updated_files += 1;
            }
        } else {
            std::fs::write(&p, data).with_context(|| format!("写入失败：{}", p.display()))?;
            summary.created_files += 1;
            summary.created_paths.push(rel.clone());
        }
        done += 1;
    }

    for (rel, src) in &plan.copy_files {
        cb(total, done, rel);
        let p = plan.root.join(rel);
        ensure_parent(&p, &mut summary)?;
        let data =
            std::fs::read(src).with_context(|| format!("读取源文件失败：{}", src.display()))?;
        if p.exists() {
            let old = std::fs::read(&p).unwrap_or_default();
            if old == data {
                summary.skipped_files += 1;
            } else {
                std::fs::write(&p, &data).with_context(|| format!("写入失败：{}", p.display()))?;
                mark_script_executable(&p);
                summary.updated_files += 1;
            }
        } else {
            std::fs::write(&p, &data).with_context(|| format!("写入失败：{}", p.display()))?;
            mark_script_executable(&p);
            summary.created_files += 1;
            summary.created_paths.push(rel.clone());
        }
        done += 1;
    }
    cb(total, total, "");

    // 空目录用 .gitkeep 占位，保证 git 能保存结构
    if plan.gitkeep {
        for d in &plan.dirs {
            let p = plan.root.join(d);
            if !p.is_dir() {
                continue;
            }
            let empty = std::fs::read_dir(&p)
                .map(|mut i| i.next().is_none())
                .unwrap_or(false);
            if empty {
                let keep = p.join(".gitkeep");
                if !keep.exists() {
                    std::fs::write(&keep, "").ok();
                    summary.gitkeep += 1;
                }
            }
        }
    }

    summary.elapsed_ms = started.elapsed().as_millis();
    Ok(summary)
}

/// 在 Unix 上让生成的 `.sh` 直接可执行；Windows 不需要。
pub(crate) fn mark_script_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.extension().and_then(|e| e.to_str()) == Some("sh") {
            if let Ok(meta) = std::fs::metadata(path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = std::fs::set_permissions(path, perms);
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn ensure_parent(p: &Path, summary: &mut Summary) -> Result<()> {
    if let Some(parent) = p.parent() {
        if !parent.exists() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("创建目录失败：{}", parent.display()))?;
            summary.created_dirs += 1;
        }
    }
    Ok(())
}

/// 向已存在的工程目录补齐模板文件：
/// 默认只新增缺失文件；`overwrite` 时同时覆盖内容不同的文件。
pub fn sync(
    plan: &Plan,
    overwrite: bool,
    dry_run: bool,
    cb: &mut dyn FnMut(usize, usize, &str),
) -> Result<SyncSummary> {
    let started = std::time::Instant::now();
    let mut sum = SyncSummary::default();
    if plan.root.exists() && !plan.root.is_dir() {
        bail!("目标不是目录：{}", plan.root.display());
    }
    if !dry_run {
        std::fs::create_dir_all(&plan.root)
            .with_context(|| format!("创建目录失败：{}", plan.root.display()))?;
    }
    for d in &plan.dirs {
        let p = plan.root.join(d);
        if !p.exists() {
            sum.created_dirs += 1;
            if !dry_run {
                std::fs::create_dir_all(&p)
                    .with_context(|| format!("创建目录失败：{}", p.display()))?;
            }
        }
    }

    let total = plan.total_files();
    let mut done = 0usize;

    let handle =
        |rel: &str, data: Vec<u8>, sum: &mut SyncSummary, dummy: &mut usize| -> Result<()> {
            let p = plan.root.join(rel);
            if !p.exists() {
                sum.added += 1;
                sum.added_paths.push(rel.to_string());
                if !dry_run {
                    if let Some(parent) = p.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(&p, &data)
                        .with_context(|| format!("写入失败：{}", p.display()))?;
                    mark_script_executable(&p);
                }
            } else {
                let old = std::fs::read(&p).unwrap_or_default();
                if old == data {
                    sum.same += 1;
                } else {
                    sum.differs += 1;
                    sum.differs_paths.push(rel.to_string());
                    if overwrite && !dry_run {
                        std::fs::write(&p, &data)
                            .with_context(|| format!("写入失败：{}", p.display()))?;
                        mark_script_executable(&p);
                        sum.updated += 1;
                    }
                }
            }
            let _ = dummy;
            Ok(())
        };

    for (rel, content) in &plan.files {
        cb(total, done, rel);
        let mut dummy = 0usize;
        handle(rel, content.as_bytes().to_vec(), &mut sum, &mut dummy)?;
        done += 1;
    }
    for (rel, data) in &plan.binary_files {
        cb(total, done, rel);
        let mut dummy = 0usize;
        handle(rel, data.clone(), &mut sum, &mut dummy)?;
        done += 1;
    }
    for (rel, src) in &plan.copy_files {
        cb(total, done, rel);
        let data =
            std::fs::read(src).with_context(|| format!("读取源文件失败：{}", src.display()))?;
        let mut dummy = 0usize;
        handle(rel, data, &mut sum, &mut dummy)?;
        done += 1;
    }
    cb(total, total, "");
    sum.elapsed_ms = started.elapsed().as_millis();
    Ok(sum)
}

/// 可选：在生成目录里执行 git init
pub fn git_init(root: &Path) -> Result<()> {
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .status()
        .context("执行 git init 失败（本机可能未安装 git）")?;
    if !status.success() {
        bail!("git init 返回非零状态：{status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_and_applies_options() {
        use crate::model::{AppendPatch, TemplateOption};
        use std::collections::BTreeMap;

        let mut tpl = Template {
            id: "demo".into(),
            description: "demo".into(),
            ..Default::default()
        };
        tpl.files
            .insert("Cargo.toml".into(), "[dependencies]\n# marker\n".into());
        let mut opt = TemplateOption {
            id: "redis".into(),
            name: "Redis".into(),
            default: true,
            notes: vec!["redis enabled".into()],
            ..Default::default()
        };
        opt.files
            .insert("src/cache.rs".into(), "pub fn ping() {}".into());
        let mut append = BTreeMap::new();
        append.insert(
            "Cargo.toml".to_string(),
            AppendPatch {
                marker: "# marker".into(),
                content: "redis = \"0.27\"".into(),
            },
        );
        opt.append = append;
        tpl.options.push(opt);
        tpl.options.push(TemplateOption {
            id: "docker".into(),
            name: "Docker".into(),
            ..Default::default()
        });

        assert_eq!(resolve_options(&tpl, &[]).unwrap().len(), 1);
        assert_eq!(resolve_options(&tpl, &["all".into()]).unwrap().len(), 2);
        assert!(resolve_options(&tpl, &["none".into()]).unwrap().is_empty());
        assert!(resolve_options(&tpl, &["nope".into()]).is_err());

        let defaults = Defaults::from(&crate::model::Settings::default());
        let plan =
            Plan::build(&tpl, "demo-app", Path::new("."), &defaults, &[], &[]).expect("build plan");
        assert!(plan.files.iter().any(|(p, _)| p == "src/cache.rs"));
        assert!(plan
            .files
            .iter()
            .any(|(p, c)| p == "Cargo.toml" && c.contains("redis")));
        assert!(plan.notes.iter().any(|n| n.contains("redis")));
    }

    #[test]
    fn rejects_unsafe_paths() {
        assert!(normalize_rel("../etc/passwd").is_err());
        assert!(normalize_rel("/abs/path").is_err());
        assert!(normalize_rel("C:/x").is_err());
        assert_eq!(normalize_rel("src\\main.rs").unwrap(), "src/main.rs");
        assert_eq!(normalize_rel("./a//b").unwrap(), "a/b");
    }
}
