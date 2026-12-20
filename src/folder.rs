//! 文件夹即模板：扫描文件夹（遵守 .gitignore / .psqcignore）、智能名称替换、
//! 直接生成工程，或打包成 TOML 模板（支持注册到用户模板库）

use crate::model::{Defaults, Template};
use crate::scaffold::{normalize_rel, Plan};
use crate::shortcuts;
use crate::vars::{pascal_case, slugify, Vars};
use anyhow::{bail, Context, Result};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const META_FILE: &str = ".psqc.toml";

/// 文件夹模板可选的元数据文件 `.psqc.toml`
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct FolderMeta {
    pub id: Option<String>,
    pub name: Option<String>,
    pub language: Option<String>,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    pub description: Option<String>,
    pub default_name: Option<String>,
    pub notes: Vec<String>,
    /// 是否启用智能名称替换（默认 true）
    pub smart: Option<bool>,
    /// 额外忽略规则（同 .gitignore 语法）
    pub exclude: Vec<String>,
    /// 模板文案的多语言覆盖，写入打包后的 `[template.i18n.*]`
    #[serde(default)]
    pub i18n: std::collections::BTreeMap<String, crate::model::LocalizedText>,
}

impl FolderMeta {
    pub fn localized_name(&self, folder_name: &str) -> String {
        crate::model::localized_entry(&self.i18n, crate::i18n::current().code())
            .and_then(|l| l.name.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.name.clone())
            .unwrap_or_else(|| format!("文件夹模板（{folder_name}）"))
    }

    pub fn localized_notes(&self) -> &[String] {
        crate::model::localized_entry(&self.i18n, crate::i18n::current().code())
            .map(|l| l.notes.as_slice())
            .filter(|n| !n.is_empty())
            .unwrap_or(&self.notes)
    }
}

/// 默认忽略的目录 / 文件（可用 .psqcignore 里的 !规则 重新包含）
const DEFAULT_IGNORES: &[&str] = &[
    ".git/",
    ".hg/",
    ".svn/",
    "node_modules/",
    "target/",
    "dist/",
    "build/",
    "out/",
    ".next/",
    ".nuxt/",
    ".svelte-kit/",
    ".turbo/",
    ".cache/",
    ".parcel-cache/",
    "__pycache__/",
    ".venv/",
    "venv/",
    ".idea/",
    ".vs/",
    ".pytest_cache/",
    ".mypy_cache/",
    ".gradle/",
    ".dart_tool/",
    ".terraform/",
    ".eggs/",
    "*.egg-info/",
    "*.pyc",
    "*.pyo",
    "*.class",
    "*.o",
    "*.obj",
    "*.pdb",
    "*.log",
    ".DS_Store",
    "Thumbs.db",
    ".gitkeep",
    META_FILE,
];

/// 打包时不参与名称替换的文件（锁文件 / 压缩产物）
const NO_RENAME_FILES: &[&str] = &[
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "cargo.lock",
    "composer.lock",
    "gemfile.lock",
    "poetry.lock",
    "uv.lock",
    "go.sum",
    "bun.lockb",
    "bun.lock",
    "flake.lock",
];

/// 文件夹名是这些通用词时不做智能替换（否则会把文件里所有 app 都换掉）
const RENAME_STOPWORDS: &[&str] = &[
    "app",
    "apps",
    "demo",
    "test",
    "main",
    "project",
    "template",
    "sample",
    "example",
    "web",
    "site",
    "docs",
    "doc",
    "src",
    "base",
    "core",
    "starter",
    "boilerplate",
    "empty",
    "new",
    "myapp",
    "hello",
    "world",
    "code",
    "repo",
    "server",
    "client",
    "frontend",
    "backend",
    "api",
    "cli",
    "lib",
    "pkg",
    "package",
];

// ---------------------------------------------------------------- 忽略规则

#[derive(Debug, Clone)]
struct Rule {
    neg: bool,
    dir_only: bool,
    anchored: bool,
    has_slash: bool,
    pat: String,
}

#[derive(Debug, Clone, Default)]
struct IgnoreSet {
    rules: Vec<Rule>,
    has_neg: bool,
}

impl IgnoreSet {
    fn parse(lines: &[String]) -> Self {
        let mut set = IgnoreSet::default();
        for raw in lines {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (neg, rest) = match line.strip_prefix('!') {
                Some(r) => (true, r),
                None => (false, line),
            };
            let anchored = rest.starts_with('/');
            let mut pat = rest.trim_start_matches('/').to_string();
            let dir_only = pat.ends_with('/');
            pat = pat.trim_end_matches('/').to_string();
            if pat.is_empty() {
                continue;
            }
            let has_slash = pat.contains('/');
            if neg {
                set.has_neg = true;
            }
            set.rules.push(Rule {
                neg,
                dir_only,
                anchored,
                has_slash,
                pat,
            });
        }
        set
    }

    /// 路径（相对、/ 分隔）是否应被忽略
    fn ignored(&self, path: &str, is_dir: bool) -> bool {
        let mut state = false;
        for r in &self.rules {
            if rule_matches(r, path, is_dir) {
                state = !r.neg;
            }
        }
        state
    }
}

fn rule_matches(r: &Rule, path: &str, is_dir: bool) -> bool {
    if r.dir_only {
        // 目录规则：自身及其内部任意层级都命中
        let mut cur = path;
        let mut first = true;
        loop {
            if match_one(r, cur, if first { is_dir } else { true }) {
                return true;
            }
            first = false;
            match cur.rfind('/') {
                Some(i) => cur = &cur[..i],
                None => break,
            }
        }
        false
    } else {
        match_one(r, path, is_dir)
    }
}

fn match_one(r: &Rule, path: &str, is_dir: bool) -> bool {
    let _ = is_dir;
    let p = r.pat.as_str();
    if r.anchored || r.has_slash {
        glob_match(p, path)
    } else {
        if glob_match(p, path) {
            return true;
        }
        path.split('/').any(|seg| glob_match(p, seg))
    }
}

/// 简化版 glob：`*` 不跨 `/`，`**` 跨层级，`?` 匹配单个非 `/` 字符
pub fn glob_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let s: Vec<char> = text.chars().collect();
    gm(&p, &s)
}

fn gm(p: &[char], s: &[char]) -> bool {
    if p.is_empty() {
        return s.is_empty();
    }
    if p[0] == '*' {
        if p.len() > 1 && p[1] == '*' {
            // ** 跨层级
            let rest = &p[2..];
            if rest.first() == Some(&'/') {
                // `**/` 可以匹配零层目录
                if gm(&rest[1..], s) {
                    return true;
                }
            }
            for i in 0..=s.len() {
                if gm(rest, &s[i..]) {
                    return true;
                }
            }
            return false;
        }
        let rest = &p[1..];
        if gm(rest, s) {
            return true;
        }
        for i in 0..s.len() {
            if s[i] == '/' {
                break;
            }
            if gm(rest, &s[i + 1..]) {
                return true;
            }
        }
        return false;
    }
    if s.is_empty() {
        return false;
    }
    if p[0] == '?' {
        return s[0] != '/' && gm(&p[1..], &s[1..]);
    }
    if p[0] == s[0] {
        return gm(&p[1..], &s[1..]);
    }
    false
}

// ---------------------------------------------------------------- 智能名称替换

#[derive(Debug, Clone)]
pub struct Renamer {
    pairs: Vec<(String, String)>,
}

impl Renamer {
    /// 依据文件夹名生成替换表；名字太短或太通用时返回 None
    pub fn for_name(name: &str) -> Option<Self> {
        let raw = name.trim();
        let slug = slugify(raw);
        if raw.is_empty() || slug.is_empty() {
            return None;
        }
        let words: Vec<&str> = slug.split('-').collect();
        if words.len() == 1
            && (slug.chars().count() < 4 || RENAME_STOPWORDS.contains(&slug.as_str()))
        {
            return None;
        }
        let snake = slug.replace('-', "_");
        let pascal = pascal_case(raw);
        let camel = {
            let mut c = pascal.chars();
            match c.next() {
                Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        };
        let upper = snake.to_uppercase();

        let mut cands: Vec<(String, &str)> = vec![
            (raw.to_string(), "{{project_name}}"),
            (pascal, "{{pascal}}"),
            (camel, "{{camel}}"),
            (snake, "{{snake}}"),
            (upper, "{{snake_upper}}"),
            (slug, "{{slug}}"),
        ];
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (lit, ph) in cands.drain(..) {
            if lit.is_empty() {
                continue;
            }
            let ascii = lit.is_ascii();
            let minlen = if ascii { 4 } else { 2 };
            if lit.chars().count() < minlen {
                continue;
            }
            // 单行通用词不再替换
            if ascii && RENAME_STOPWORDS.contains(&lit.to_lowercase().as_str()) {
                continue;
            }
            if pairs.iter().any(|(l, _)| *l == lit) {
                continue;
            }
            pairs.push((lit, ph.to_string()));
        }
        if pairs.is_empty() {
            return None;
        }
        pairs.sort_by_key(|pair| std::cmp::Reverse(pair.0.chars().count()));
        Some(Self { pairs })
    }

    /// 替换文本中出现的文件夹名，返回 (新文本, 替换次数)
    pub fn rename(&self, s: &str) -> (String, usize) {
        let mut cur = s.to_string();
        let mut total = 0usize;
        for (lit, ph) in &self.pairs {
            let (next, n) = replace_token(&cur, lit, ph);
            if n > 0 {
                cur = next;
                total += n;
            }
        }
        (cur, total)
    }

    pub fn describe(&self) -> String {
        self.pairs
            .iter()
            .map(|(l, p)| format!("{l} → {p}"))
            .collect::<Vec<_>>()
            .join("  ")
    }
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// 按词边界替换字面量（避免 shop 把 shopping 改坏）
fn replace_token(s: &str, lit: &str, ph: &str) -> (String, usize) {
    if lit.is_empty() || !s.contains(lit) {
        return (s.to_string(), 0);
    }
    let sep = lit.contains('-') || lit.contains('_');
    let boundary = |c: char| -> bool {
        if sep {
            c.is_ascii_alphanumeric() || c == '_'
        } else {
            is_word_char(c)
        }
    };
    let mut out = String::with_capacity(s.len());
    let mut count = 0usize;
    let mut i = 0usize;
    while i < s.len() {
        if s[i..].starts_with(lit) {
            let prev = s[..i].chars().next_back();
            let next = s[i + lit.len()..].chars().next();
            let ok_prev = prev.map(|c| !boundary(c)).unwrap_or(true);
            let ok_next = next.map(|c| !boundary(c)).unwrap_or(true);
            if ok_prev && ok_next {
                out.push_str(ph);
                i += lit.len();
                count += 1;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, count)
}

fn skip_rename_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_lowercase();
    if NO_RENAME_FILES.contains(&name.as_str()) {
        return true;
    }
    name.ends_with(".min.js")
        || name.ends_with(".min.css")
        || name.ends_with(".map")
        || name.ends_with(".snap")
}

// ---------------------------------------------------------------- 扫描

#[derive(Debug, Clone)]
pub struct ScanOpts {
    pub excludes: Vec<String>,
    pub use_gitignore: bool,
    /// 是否把二进制文件读进内存（打包 --binary 或直接生成时 true）
    pub keep_binary: bool,
    /// 大于该值的文本按二进制处理
    pub max_text_bytes: u64,
    /// 超过该值的文件直接跳过
    pub max_binary_bytes: u64,
}

impl Default for ScanOpts {
    fn default() -> Self {
        Self {
            excludes: Vec::new(),
            use_gitignore: true,
            keep_binary: true,
            max_text_bytes: 2 * 1024 * 1024,
            max_binary_bytes: 32 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone)]
pub enum FileKind {
    Text(String),
    Binary(Vec<u8>),
}

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub rel: String,
    #[allow(dead_code)]
    pub size: u64,
    pub kind: FileKind,
}

#[derive(Debug)]
pub struct FolderScan {
    #[allow(dead_code)]
    pub root: PathBuf,
    pub meta: FolderMeta,
    pub files: Vec<ScannedFile>,
    /// 真正空的目录（相对路径），由模板的 dirs 字段承载
    pub empty_dirs: Vec<String>,
    /// 因忽略规则跳过的条目（只展示前若干条）
    pub ignored: Vec<String>,
    /// 跳过的大文件 / 符号链接 / 读取失败
    pub skipped: Vec<String>,
    pub total_bytes: u64,
}

pub fn read_meta(root: &Path) -> Result<FolderMeta> {
    let p = root.join(META_FILE);
    if !p.exists() {
        return Ok(FolderMeta::default());
    }
    let text = std::fs::read_to_string(&p).with_context(|| format!("读取 {} 失败", p.display()))?;
    toml::from_str::<FolderMeta>(&text).with_context(|| format!("解析 {} 失败", p.display()))
}

pub fn looks_binary(bytes: &[u8]) -> bool {
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return true;
    }
    std::str::from_utf8(bytes).is_err()
}

/// 扫描文件夹
pub fn scan_folder(root: &Path, opts: &ScanOpts) -> Result<FolderScan> {
    if !root.exists() {
        bail!("文件夹不存在：{}", root.display());
    }
    if !root.is_dir() {
        bail!("不是文件夹：{}", root.display());
    }
    let meta = read_meta(root)?;
    let mut lines: Vec<String> = DEFAULT_IGNORES.iter().map(|s| s.to_string()).collect();
    if opts.use_gitignore {
        if let Ok(text) = std::fs::read_to_string(root.join(".gitignore")) {
            lines.extend(text.lines().map(|l| l.to_string()));
        }
    }
    if let Ok(text) = std::fs::read_to_string(root.join(".psqcignore")) {
        lines.extend(text.lines().map(|l| l.to_string()));
    }
    lines.extend(meta.exclude.iter().cloned());
    lines.extend(opts.excludes.iter().cloned());
    let ign = IgnoreSet::parse(&lines);

    let mut scan = FolderScan {
        root: root.to_path_buf(),
        meta,
        files: Vec::new(),
        empty_dirs: Vec::new(),
        ignored: Vec::new(),
        skipped: Vec::new(),
        total_bytes: 0,
    };
    walk(root, "", &ign, opts, &mut scan);
    scan.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    scan.empty_dirs.sort();
    Ok(scan)
}

fn walk(dir: &Path, rel: &str, ign: &IgnoreSet, opts: &ScanOpts, scan: &mut FolderScan) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        scan.skipped.push(format!(
            "{}（无法读取目录）",
            if rel.is_empty() { "." } else { rel }
        ));
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let child = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            scan.skipped.push(format!("{child}（无法识别类型）"));
            continue;
        };
        if ft.is_symlink() {
            scan.skipped.push(format!("{child}（符号链接，已跳过）"));
            continue;
        }
        if ft.is_dir() {
            if ign.ignored(&child, true) {
                if scan.ignored.len() < 24 {
                    scan.ignored.push(format!("{child}/"));
                }
                continue;
            }
            // 真正空目录（或只含 .gitkeep）直接记录，由模板的 dirs 承载
            let mut children: Vec<String> = std::fs::read_dir(&path)
                .map(|r| {
                    r.flatten()
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .collect()
                })
                .unwrap_or_default();
            children.sort();
            if children.is_empty() || children.iter().all(|c| c == ".gitkeep") {
                scan.empty_dirs.push(child);
                continue;
            }
            walk(&path, &child, ign, opts, scan);
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        if ign.ignored(&child, false) {
            if scan.ignored.len() < 24 && scan.ignored.len() < 100 {
                scan.ignored.push(child);
            }
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if size > opts.max_binary_bytes {
            scan.skipped.push(format!(
                "{child}（{} KB，超过 {} KB 上限）",
                size / 1024,
                opts.max_binary_bytes / 1024
            ));
            continue;
        }
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                scan.skipped.push(format!("{child}（读取失败：{e}）"));
                continue;
            }
        };
        let is_text = size <= opts.max_text_bytes && !looks_binary(&bytes);
        if is_text {
            match String::from_utf8(bytes) {
                Ok(text) => {
                    scan.total_bytes += size;
                    scan.files.push(ScannedFile {
                        rel: child,
                        size,
                        kind: FileKind::Text(text),
                    });
                }
                Err(e) => {
                    if opts.keep_binary {
                        let b = e.into_bytes();
                        scan.total_bytes += b.len() as u64;
                        scan.files.push(ScannedFile {
                            rel: child,
                            size,
                            kind: FileKind::Binary(b),
                        });
                    } else {
                        scan.skipped.push(format!("{child}（二进制，未包含）"));
                    }
                }
            }
        } else if opts.keep_binary {
            scan.total_bytes += size;
            scan.files.push(ScannedFile {
                rel: child,
                size,
                kind: FileKind::Binary(bytes),
            });
        } else {
            let reason = if size > opts.max_text_bytes {
                format!("{child}（{} KB，文本过大未打包）", size / 1024)
            } else {
                format!("{child}（二进制，未打包，可加 --binary 包含）")
            };
            scan.skipped.push(reason);
        }
    }
}

// ---------------------------------------------------------------- 文件夹 → 模板（pack）

#[derive(Debug)]
pub struct PackReport {
    pub template: Template,
    pub file_count: usize,
    pub binary_count: usize,
    pub replacements: usize,
    pub renamed_paths: usize,
    pub skipped: Vec<String>,
    pub ignored: Vec<String>,
    pub smart_used: bool,
    pub smart_desc: String,
}

/// 把文件夹打包成 Template（文本 + 可选 base64 二进制）
pub fn pack_folder(
    root: &Path,
    id: Option<&str>,
    name: Option<&str>,
    no_smart: bool,
    binary: bool,
    excludes: &[String],
) -> Result<PackReport> {
    let opts = ScanOpts {
        excludes: excludes.to_vec(),
        use_gitignore: true,
        keep_binary: binary,
        max_text_bytes: 512 * 1024,
        max_binary_bytes: 4 * 1024 * 1024,
    };
    let scan = scan_folder(root, &opts)?;
    let folder_name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "template".to_string());
    let auto_id = slugify(&folder_name);
    let auto_id = if auto_id.is_empty() {
        "custom-template".to_string()
    } else {
        auto_id
    };
    let meta = &scan.meta;
    let id = id
        .map(|s| s.trim().to_string())
        .or_else(|| meta.id.clone())
        .unwrap_or(auto_id);
    validate_id(&id)?;

    let smart_allowed = !no_smart && meta.smart.unwrap_or(true);
    let renamer = if smart_allowed {
        Renamer::for_name(&folder_name)
    } else {
        None
    };
    let smart_used = renamer.is_some();
    let smart_desc = renamer.as_ref().map(|r| r.describe()).unwrap_or_default();

    let mut files: std::collections::BTreeMap<String, String> = Default::default();
    let mut binary_files: std::collections::BTreeMap<String, String> = Default::default();
    let mut replacements = 0usize;
    let mut renamed_paths = 0usize;
    let mut binary_count = 0usize;

    for f in &scan.files {
        let skip_rename = skip_rename_file(&f.rel);
        let new_rel = if let Some(r) = &renamer {
            if skip_rename {
                f.rel.clone()
            } else {
                let (p, n) = r.rename(&f.rel);
                renamed_paths += usize::from(p != f.rel);
                let _ = n;
                p
            }
        } else {
            f.rel.clone()
        };
        let rel = normalize_rel(&new_rel).with_context(|| format!("路径非法：{}", f.rel))?;
        match &f.kind {
            FileKind::Text(text) => {
                let mut content = text.replace("\r\n", "\n").replace('\r', "\n");
                if let Some(r) = &renamer {
                    if !skip_rename {
                        let (t, n) = r.rename(&content);
                        content = t;
                        replacements += n;
                    }
                }
                if files.contains_key(&rel) {
                    bail!("名称替换后路径冲突：{}（来自 {}）", rel, f.rel);
                }
                files.insert(rel, content);
            }
            FileKind::Binary(bytes) => {
                if binary_files.contains_key(&rel) || files.contains_key(&rel) {
                    bail!("名称替换后路径冲突：{}（来自 {}）", rel, f.rel);
                }
                binary_count += 1;
                binary_files.insert(rel, base64::engine::general_purpose::STANDARD.encode(bytes));
            }
        }
    }

    let mut dirs: Vec<String> = Vec::new();
    for d in &scan.empty_dirs {
        let new_rel = if let Some(r) = &renamer {
            let (p, _) = r.rename(d);
            p
        } else {
            d.clone()
        };
        if let Ok(rel) = normalize_rel(&new_rel) {
            if !dirs.contains(&rel) {
                dirs.push(rel);
            }
        }
    }

    let file_count = files.len() + binary_files.len();
    if file_count == 0 && dirs.is_empty() {
        bail!(
            "文件夹 {} 里没有可打包的内容（全部被忽略或是空目录）",
            root.display()
        );
    }

    let template = Template {
        id: id.clone(),
        name: Some(
            name.map(|s| s.to_string())
                .or_else(|| meta.name.clone())
                .unwrap_or_else(|| format!("{folder_name}（文件夹模板）")),
        ),
        aliases: meta.aliases.clone(),
        language: meta
            .language
            .clone()
            .unwrap_or_else(|| "Folder".to_string()),
        tags: if meta.tags.is_empty() {
            vec!["custom".to_string(), "folder".to_string()]
        } else {
            meta.tags.clone()
        },
        description: meta.description.clone().unwrap_or_else(|| {
            format!(
                "由文件夹 {} 打包的模板：{} 个文件{}。",
                folder_name,
                file_count,
                if binary_count > 0 {
                    format!("（含 {binary_count} 个二进制）")
                } else {
                    String::new()
                }
            )
        }),
        default_name: meta.default_name.clone().or_else(|| {
            let s = slugify(&folder_name);
            if s.is_empty() {
                None
            } else {
                Some(format!("{s}-copy"))
            }
        }),
        requires: Vec::new(),
        notes: if meta.notes.is_empty() {
            vec!["按项目需要安装依赖并运行".to_string()]
        } else {
            meta.notes.clone()
        },
        dirs,
        options: Vec::new(),
        files,
        binary_files,
        i18n: meta.i18n.clone(),
    };

    Ok(PackReport {
        template,
        file_count,
        binary_count,
        replacements,
        renamed_paths,
        skipped: scan.skipped,
        ignored: scan.ignored,
        smart_used,
        smart_desc,
    })
}

pub fn validate_id(id: &str) -> Result<()> {
    if id.is_empty() {
        bail!("模板 id 不能为空");
    }
    if id.chars().any(|c| c.is_whitespace()) {
        bail!("模板 id 不能包含空白：{id:?}");
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
    {
        bail!("模板 id 只能包含字母、数字、- _ . +：{id:?}");
    }
    Ok(())
}

// ---------------------------------------------------------------- TOML 输出

/// TOML 基本字符串转义
pub fn toml_basic(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04X}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 文本内容：优先用可读的多行字面量 `'''...'''`，否则退回转义字符串
fn toml_content(s: &str) -> String {
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    let bad_ctrl = s
        .chars()
        .any(|c| ((c as u32) < 0x20 && c != '\n' && c != '\t') || c as u32 == 0x7f);
    let can_literal = !s.contains("'''") && !s.ends_with('\'') && !s.starts_with('\n') && !bad_ctrl;
    if can_literal {
        format!("'''\n{s}'''")
    } else {
        toml_basic(&s)
    }
}

fn toml_str_array(items: &[String]) -> String {
    format!(
        "[{}]",
        items
            .iter()
            .map(|s| toml_basic(s))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// 把 Template 写成可读的 TOML（可被配置文件直接加载）
pub fn template_to_toml(t: &Template, header_comment: Option<&str>) -> String {
    let mut out = String::new();
    if let Some(c) = header_comment {
        for line in c.lines() {
            out.push_str("# ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push_str("[[template]]\n");
    out.push_str(&format!("id = {}\n", toml_basic(&t.id)));
    if let Some(n) = &t.name {
        out.push_str(&format!("name = {}\n", toml_basic(n)));
    }
    out.push_str(&format!("language = {}\n", toml_basic(&t.language)));
    if !t.aliases.is_empty() {
        out.push_str(&format!("aliases = {}\n", toml_str_array(&t.aliases)));
    }
    if !t.tags.is_empty() {
        out.push_str(&format!("tags = {}\n", toml_str_array(&t.tags)));
    }
    if let Some(d) = &t.default_name {
        out.push_str(&format!("default_name = {}\n", toml_basic(d)));
    }
    if !t.requires.is_empty() {
        out.push_str(&format!("requires = {}\n", toml_str_array(&t.requires)));
    }
    if !t.description.is_empty() {
        out.push_str(&format!("description = {}\n", toml_basic(&t.description)));
    }
    if !t.notes.is_empty() {
        out.push_str(&format!("notes = {}\n", toml_str_array(&t.notes)));
    }
    if !t.dirs.is_empty() {
        out.push_str(&format!("dirs = {}\n", toml_str_array(&t.dirs)));
    }
    for (lang, loc) in &t.i18n {
        if loc.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "\n[template.i18n.{}]\n",
            toml_basic(&lang.to_ascii_lowercase())
        ));
        if let Some(n) = &loc.name {
            out.push_str(&format!("name = {}\n", toml_basic(n)));
        }
        if !loc.description.is_empty() {
            out.push_str(&format!("description = {}\n", toml_basic(&loc.description)));
        }
        if !loc.notes.is_empty() {
            out.push_str(&format!("notes = {}\n", toml_str_array(&loc.notes)));
        }
    }
    if !t.files.is_empty() {
        out.push_str("\n[template.files]\n");
        for (k, v) in &t.files {
            out.push_str(&format!("{} = {}\n", toml_basic(k), toml_content(v)));
        }
    }
    if !t.binary_files.is_empty() {
        out.push_str("\n[template.binary_files]\n");
        for (k, v) in &t.binary_files {
            out.push_str(&format!("{} = {}\n", toml_basic(k), toml_basic(v)));
        }
    }
    out
}

/// 注册到用户模板目录，返回写入路径
pub fn register_template(template: &Template, source_desc: &str) -> Result<PathBuf> {
    validate_id(&template.id)?;
    let dir = crate::config::user_template_dir()
        .ok_or_else(|| anyhow::anyhow!("无法确定用户模板目录（缺少 APPDATA / HOME）"))?;
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("创建模板目录失败：{}", dir.display()))?;
    let safe: String = template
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
    let path = dir.join(format!("{safe}.toml"));
    let header = format!(
        "由 psqc pack 自动生成 · 来源：{source_desc}\n可在 `psqc list` / `psqc ui` 中直接使用；删除本文件即可移除模板"
    );
    let text = template_to_toml(template, Some(&header));
    std::fs::write(&path, text).with_context(|| format!("写入失败：{}", path.display()))?;
    Ok(path)
}

// ---------------------------------------------------------------- 文件夹 → 直接生成工程

/// 判断 key 是否明显是文件夹路径（含分隔符、盘符或以 . 开头）
pub fn looks_like_path(key: &str) -> bool {
    key.starts_with('.')
        || key.starts_with('/')
        || key.starts_with('\\')
        || key.contains('/')
        || key.contains('\\')
        || (key.len() >= 2 && key.as_bytes()[1] == b':')
}

/// 以文件夹为模板构建生成计划（文本渲染变量 + 智能替换，二进制原样复制）
pub fn build_folder_plan(
    root: &Path,
    name: &str,
    base_dir: &Path,
    defaults: &Defaults,
    extra: &[(String, String)],
    no_smart: bool,
    excludes: &[String],
) -> Result<Plan> {
    if name.contains('/') || name.contains('\\') {
        bail!("工程名不能包含路径分隔符：{name}");
    }
    let opts = ScanOpts {
        excludes: excludes.to_vec(),
        use_gitignore: true,
        keep_binary: true,
        max_text_bytes: 2 * 1024 * 1024,
        max_binary_bytes: 64 * 1024 * 1024,
    };
    let scan = scan_folder(root, &opts)?;
    let folder_name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "template".to_string());
    let meta = &scan.meta;
    let id = meta
        .id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            let s = slugify(&folder_name);
            if s.is_empty() {
                "folder".to_string()
            } else {
                s
            }
        });

    let pseudo = Template {
        id: id.clone(),
        language: meta
            .language
            .clone()
            .unwrap_or_else(|| "Folder".to_string()),
        ..Default::default()
    };
    let vars = Vars::build(name, &pseudo, defaults, extra)?;
    let mut unknown = BTreeSet::new();

    let smart_allowed = !no_smart && meta.smart.unwrap_or(true);
    let renamer = if smart_allowed {
        Renamer::for_name(&folder_name)
    } else {
        None
    };

    let mut files: Vec<(String, String)> = Vec::new();
    let mut binary_files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut replacements = 0usize;

    for f in &scan.files {
        let skip_rename = skip_rename_file(&f.rel);
        let smart_rel = match (&renamer, skip_rename) {
            (Some(r), false) => r.rename(&f.rel).0,
            _ => f.rel.clone(),
        };
        let rel = vars.render(&smart_rel, &mut unknown).replace('\\', "/");
        let rel = normalize_rel(&rel).with_context(|| format!("模板中的路径非法：{}", f.rel))?;
        match &f.kind {
            FileKind::Text(text) => {
                let smart_text = match (&renamer, skip_rename) {
                    (Some(r), false) => {
                        let (t, n) = r.rename(text);
                        replacements += n;
                        t
                    }
                    _ => text.clone(),
                };
                let content = vars.render(&smart_text, &mut unknown);
                files.push((rel, content));
            }
            FileKind::Binary(bytes) => {
                binary_files.push((rel, bytes.clone()));
            }
        }
    }

    let mut dirs: Vec<String> = Vec::new();
    for d in &scan.empty_dirs {
        let smart_d = match &renamer {
            Some(r) => r.rename(d).0,
            None => d.clone(),
        };
        let rel = vars.render(&smart_d, &mut unknown).replace('\\', "/");
        if let Ok(rel) = normalize_rel(&rel) {
            if !dirs.contains(&rel) {
                dirs.push(rel);
            }
        }
    }

    if files.is_empty() && binary_files.is_empty() && dirs.is_empty() {
        bail!(
            "文件夹 {} 里没有可用内容（全部被忽略或是空目录）",
            root.display()
        );
    }

    // 冲突检查
    let all_files: Vec<&String> = files
        .iter()
        .map(|(p, _)| p)
        .chain(binary_files.iter().map(|(p, _)| p))
        .collect();
    for f in &all_files {
        if dirs.iter().any(|d| d == *f) {
            bail!("路径 {f} 同时被当作文件和目录");
        }
    }
    for i in 0..all_files.len() {
        for j in (i + 1)..all_files.len() {
            if all_files[i] == all_files[j] {
                bail!("模板中的多个文件生成了同一路径：{}", all_files[i]);
            }
        }
    }

    if !scan.skipped.is_empty() {
        warnings.push(format!(
            "已跳过 {} 个文件：{}",
            scan.skipped.len(),
            scan.skipped
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join("、")
        ));
    }
    if let Some(r) = &renamer {
        if replacements > 0 {
            warnings.push(format!("智能替换：{} 处（{}）", replacements, r.describe()));
        }
    }
    for k in &unknown {
        if let Some(hit) = vars.suggest(k) {
            warnings.push(format!(
                "占位符 {{{{{k}}}}} 没有定义，是否想用 {{{{{hit}}}}}？"
            ));
        }
    }

    let notes: Vec<String> = if meta.localized_notes().is_empty() {
        Vec::new()
    } else {
        meta.localized_notes()
            .iter()
            .map(|n| vars.render(n, &mut BTreeSet::new()))
            .collect()
    };
    let template_name = meta.localized_name(&folder_name);

    // 文件夹模板同样补跨平台快捷脚本；文件夹里已有的同名脚本优先。
    for (path, content) in shortcuts::generate(&id, &notes, &files) {
        if !dirs.iter().any(|d| d == &path) && !binary_files.iter().any(|(p, _)| p == &path) {
            files.push((path, content));
        }
    }

    Ok(Plan {
        template_id: id,
        template_name,
        language: pseudo.language.clone(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_basics() {
        assert!(glob_match("*.log", "a.log"));
        assert!(!glob_match("*.log", "dir/a.log"));
        assert!(glob_match("**/*.log", "dir/sub/a.log"));
        assert!(glob_match("**/*.log", "a.log"));
        assert!(glob_match("src/*.rs", "src/main.rs"));
        assert!(!glob_match("src/*.rs", "src/sub/main.rs"));
        assert!(glob_match("build", "build"));
        assert!(glob_match("?.txt", "a.txt"));
    }

    #[test]
    fn ignore_rules() {
        let ign = IgnoreSet::parse(&[
            "build/".into(),
            "*.log".into(),
            "!keep.log".into(),
            "/rootonly.txt".into(),
        ]);
        assert!(ign.ignored("build", true));
        assert!(ign.ignored("build/a/b.o", false));
        assert!(ign.ignored("x/a.log", false));
        assert!(!ign.ignored("x/keep.log", false));
        assert!(ign.ignored("rootonly.txt", false));
        assert!(!ign.ignored("sub/rootonly.txt", false));
    }

    #[test]
    fn rename_respects_boundaries() {
        let r = Renamer::for_name("my-shop").unwrap();
        let (s, n) = r.rename("my_shop = MyShop(my-shop) myShop App");
        assert_eq!(n, 4, "{s}");
        assert_eq!(s, "{{snake}} = {{pascal}}({{project_name}}) {{camel}} App");
        // 通用词不替换
        assert!(Renamer::for_name("app").is_none());
        // 避免把 shopping 改坏
        let r = Renamer::for_name("shop").unwrap();
        let (s, n) = r.rename("shop shopping my-shop my_shop");
        assert_eq!(n, 1, "{s}");
        assert_eq!(s, "{{project_name}} shopping my-shop my_shop");
    }

    #[test]
    fn toml_roundtrip() {
        let t = Template {
            id: "demo".into(),
            name: Some("演示 \"模板\"".into()),
            language: "Text".into(),
            files: [("a.txt".to_string(), "hello ''' world\n".to_string())]
                .into_iter()
                .collect(),
            binary_files: [("b.bin".to_string(), "AQID".to_string())]
                .into_iter()
                .collect(),
            i18n: [(
                "en".to_string(),
                crate::model::LocalizedText {
                    name: Some("Demo \"template\"".into()),
                    description: "English demo".into(),
                    notes: vec!["run it".into()],
                },
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let s = template_to_toml(&t, None);
        let cfg: crate::model::Config = toml::from_str(&s).unwrap();
        assert_eq!(cfg.templates.len(), 1);
        assert_eq!(cfg.templates[0].files["a.txt"], "hello ''' world\n");
        assert_eq!(cfg.templates[0].binary_files["b.bin"], "AQID");
        assert_eq!(
            cfg.templates[0].i18n["en"].name.as_deref(),
            Some("Demo \"template\"")
        );
    }

    #[test]
    fn multiline_literal_roundtrip() {
        for content in [
            "abc\n",
            "",
            "a'''b\n",
            "'quoted'\n",
            "\nleading\n",
            "tab\there\n",
        ] {
            let s = toml_content(content);
            let doc = format!("v = {s}\n");
            #[derive(Deserialize)]
            struct D {
                v: String,
            }
            let d: D = toml::from_str(&doc).unwrap_or_else(|e| panic!("{content:?} -> {s}: {e}"));
            assert_eq!(d.v, content);
        }
    }
}
