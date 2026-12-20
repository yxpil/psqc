//! 交互式 TUI：搜索、预览、输入工程名、从文件夹导入（Claude Code 风格暖色界面）

use crate::i18n::{self, t, tf};
use crate::model::{Config, Defaults, Template};
use crate::smart::{self, Hit};
use crate::ui::{clip, display_width, mix, ACCENT_LIGHT};
use crate::{folder, scaffold, tree};
use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Padding, Paragraph, Wrap};
use ratatui::Frame;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// 调色板（纯黑底 + 青色强调）
const BG: Color = Color::Black;
const PANEL_SEL: Color = Color::Rgb(12, 46, 54);
const TEXT: Color = Color::Rgb(224, 242, 245);
const MUTED: Color = Color::Rgb(122, 150, 156);
const ACCENT_C: Color = Color::Rgb(56, 190, 200);
const ACCENT_LIGHT_C: Color = Color::Rgb(186, 244, 248);
const DIM_ACCENT_C: Color = Color::Rgb(34, 116, 126);
const BLUE: Color = Color::Rgb(129, 180, 240);
const GREEN: Color = Color::Rgb(140, 214, 174);
const YELLOW: Color = Color::Rgb(226, 196, 120);

#[derive(Debug, Clone)]
pub enum Choice {
    Template(String),
    Folder(PathBuf),
}

#[derive(Debug, Clone)]
pub enum UiOutcome {
    Create {
        choice: Choice,
        name: String,
        git: bool,
        options: Vec<String>,
    },
    /// 已把当前目录注册成用户模板；main 会把它并入配置并重新进入列表
    Imported {
        template: Box<Template>,
        message: String,
    },
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    List,
    Options,
    Name,
    Folder,
    Import,
}

/// 列表模式：← → 切换
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    All,
    Fav,
    Recent,
}

impl View {
    fn label(self) -> &'static str {
        match self {
            View::All => t("tui.templates"),
            View::Fav => t("tui.favorites"),
            View::Recent => t("tui.recent"),
        }
    }
    fn icon(self) -> &'static str {
        match self {
            View::All => "✦",
            View::Fav => "★",
            View::Recent => "◷",
        }
    }
    fn step(self, dir: i32) -> Self {
        let all = [View::All, View::Fav, View::Recent];
        let i = all.iter().position(|v| *v == self).unwrap_or(0) as i32;
        all[((i + dir).rem_euclid(3)) as usize]
    }
}

fn fav_path() -> Option<PathBuf> {
    crate::config::config_dir().map(|d| d.join("favorites.txt"))
}

fn load_favs() -> Vec<String> {
    let Some(p) = fav_path() else {
        return Vec::new();
    };
    std::fs::read_to_string(p)
        .map(|t| {
            t.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .collect()
        })
        .unwrap_or_default()
}

fn save_favs(list: &[String]) {
    let Some(p) = fav_path() else { return };
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut text = String::from("# psqc 收藏的模板（一行一个 id）\n");
    for id in list {
        text.push_str(id);
        text.push('\n');
    }
    let _ = std::fs::write(p, text);
}

/// 最近使用过的模板 id（按时间倒序、去重）
fn load_recent() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in crate::history::load().iter().rev() {
        if !e.template.is_empty() && !out.contains(&e.template) {
            out.push(e.template.clone());
        }
        if out.len() >= 30 {
            break;
        }
    }
    out
}

struct Input {
    text: String,
    /// 光标位置（按字符计）
    pos: usize,
}

impl Input {
    fn new() -> Self {
        Self {
            text: String::new(),
            pos: 0,
        }
    }
    fn byte_idx(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(i, _)| i)
            .unwrap_or(self.text.len())
    }
    fn insert(&mut self, c: char) {
        let i = self.byte_idx(self.pos);
        self.text.insert(i, c);
        self.pos += 1;
    }
    fn backspace(&mut self) {
        if self.pos > 0 {
            let i = self.byte_idx(self.pos - 1);
            self.text.remove(i);
            self.pos -= 1;
        }
    }
    fn delete(&mut self) {
        if self.pos < self.text.chars().count() {
            let i = self.byte_idx(self.pos);
            self.text.remove(i);
        }
    }
    fn left(&mut self) {
        self.pos = self.pos.saturating_sub(1);
    }
    fn right(&mut self) {
        if self.pos < self.text.chars().count() {
            self.pos += 1;
        }
    }
    fn clear(&mut self) {
        self.text.clear();
        self.pos = 0;
    }
}

struct State<'a> {
    cfg: &'a Config,
    defaults: &'a Defaults,
    base_dir: PathBuf,
    query: String,
    hits: Vec<Hit<'a>>,
    selected: usize,
    offset: usize,
    stage: Stage,
    view: View,
    favorites: Vec<String>,
    recent: Vec<String>,
    name_input: Input,
    folder_input: Input,
    /// 导入当前目录：来源、模板名、是否打包二进制
    import_path: PathBuf,
    import_name: Input,
    import_binary: bool,
    choice: Option<Choice>,
    default_name: String,
    git: bool,
    status: Option<String>,
    tree_cache: Option<(String, Vec<String>)>,
    /// 用户配置文件路径（Ctrl+L 切换语言后写回；None 表示写默认用户配置）
    config_source: Option<PathBuf>,
    /// 当前模板已勾选的可选项（id）
    selected_options: Vec<String>,
    /// 选项列表光标
    option_index: usize,
    /// 用户是否动过选项（用于区分“全不选”和“未选择”）
    options_touched: bool,
}

impl<'a> State<'a> {
    fn refilter(&mut self) {
        let keep_id = self.hits.get(self.selected).map(|h| h.tpl.id.clone());
        let q = self.query.clone();
        let mut hits = smart::search(self.cfg, &q);
        if smart::query_tokens(&q).is_empty() {
            hits.sort_by(|a, b| {
                a.tpl
                    .language
                    .to_lowercase()
                    .cmp(&b.tpl.language.to_lowercase())
                    .then_with(|| a.tpl.id.cmp(&b.tpl.id))
            });
        }
        match self.view {
            View::All => {}
            View::Fav => hits.retain(|h| self.favorites.iter().any(|f| f == &h.tpl.id)),
            View::Recent => {
                let order = self.recent.clone();
                hits.retain(|h| order.iter().any(|o| o == &h.tpl.id));
                hits.sort_by_key(|h| {
                    order
                        .iter()
                        .position(|o| o == &h.tpl.id)
                        .unwrap_or(usize::MAX)
                });
            }
        }
        self.hits = hits;
        self.selected = keep_id
            .and_then(|id| self.hits.iter().position(|h| h.tpl.id == id))
            .unwrap_or(0);
        self.offset = 0;
    }

    fn current(&self) -> Option<&'a Template> {
        self.hits.get(self.selected).map(|h| h.tpl)
    }

    fn switch_view(&mut self, dir: i32) {
        self.view = self.view.step(dir);
        self.query.clear();
        self.refilter();
        let n = self.hits.len();
        self.status = Some(tf(
            "tui.view_status",
            &[
                ("icon", self.view.icon().to_string()),
                ("label", self.view.label().to_string()),
                ("n", n.to_string()),
            ],
        ));
    }

    fn toggle_fav(&mut self) {
        let Some(t) = self.current() else { return };
        let id = t.id.clone();
        if let Some(pos) = self.favorites.iter().position(|f| f == &id) {
            self.favorites.remove(pos);
            self.status = Some(tf("tui.fav_removed", &[("id", id)]));
        } else {
            self.favorites.push(id.clone());
            self.favorites.sort();
            self.status = Some(tf("tui.fav_added", &[("id", id)]));
        }
        save_favs(&self.favorites);
        if self.view == View::Fav {
            self.refilter();
        }
    }

    fn is_fav(&self, id: &str) -> bool {
        self.favorites.iter().any(|f| f == id)
    }

    /// Ctrl+L：在 10 种界面语言间循环（本次会话生效，持久化用 `psqc lang`）
    fn cycle_lang(&mut self) {
        let all = i18n::Lang::ALL;
        let cur = i18n::current();
        let idx = all.iter().position(|l| *l == cur).unwrap_or(0);
        let next = all[(idx + 1) % all.len()];
        i18n::set(next);
        let _ = crate::config::set_language(next.code(), self.config_source.as_deref());
        self.status = Some(tf(
            "tui.lang_switched",
            &[("lang", next.native().to_string())],
        ));
    }
}

fn default_name_for(t: &Template) -> String {
    t.default_name
        .clone()
        .unwrap_or_else(|| format!("{}-app", t.id))
}

/// 与 folder::register_template 一致的文件名归一化，用于检测磁盘上的同名模板
fn id_safe(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

fn id_file_stem(id: &str) -> String {
    id_safe(id).to_ascii_lowercase()
}

fn template_id_taken(id: &str, cfg: &Config) -> bool {
    if cfg.templates.iter().any(|t| t.id.eq_ignore_ascii_case(id)) {
        return true;
    }
    crate::config::user_template_dir()
        .map(|d| d.join(format!("{}.toml", id_file_stem(id))).exists())
        .unwrap_or(false)
}

/// 从模板名派生 ASCII id；重名时追加 -2、-3……
fn unique_template_id(name: &str, folder: &Path, cfg: &Config) -> String {
    let folder_name = folder
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut base = crate::vars::slugify(name);
    if base.is_empty() {
        base = crate::vars::slugify(&folder_name);
    }
    if base.is_empty() {
        base = "custom-template".to_string();
    }
    let base = id_safe(&base);
    let base = if base.is_empty() {
        "custom-template".to_string()
    } else {
        base
    };
    if !template_id_taken(&base, cfg) {
        return base;
    }
    for n in 2..10_000 {
        let cand = format!("{base}-{n}");
        if !template_id_taken(&cand, cfg) {
            return cand;
        }
    }
    format!("{base}-{}", std::process::id())
}

/// 启动交互界面；返回用户的选择（Quit 表示取消）
pub fn run(
    cfg: &Config,
    defaults: &Defaults,
    preselect: Option<&str>,
    base_dir: PathBuf,
    git: bool,
    config_source: Option<PathBuf>,
    notice: Option<String>,
) -> Result<UiOutcome> {
    let mut terminal = ratatui::init();
    let res = run_inner(
        &mut terminal,
        Start {
            cfg,
            defaults,
            preselect,
            base_dir,
            git,
            config_source,
            notice,
        },
    );
    ratatui::restore();
    res
}

struct Start<'a> {
    cfg: &'a Config,
    defaults: &'a Defaults,
    preselect: Option<&'a str>,
    base_dir: PathBuf,
    git: bool,
    config_source: Option<PathBuf>,
    notice: Option<String>,
}

fn run_inner(terminal: &mut ratatui::DefaultTerminal, start: Start<'_>) -> Result<UiOutcome> {
    let Start {
        cfg,
        defaults,
        preselect,
        base_dir,
        git,
        config_source,
        notice,
    } = start;
    let mut st = State {
        cfg,
        defaults,
        base_dir,
        query: String::new(),
        hits: Vec::new(),
        selected: 0,
        offset: 0,
        stage: Stage::List,
        view: View::All,
        favorites: load_favs(),
        recent: load_recent(),
        name_input: Input::new(),
        folder_input: Input::new(),
        import_path: std::env::current_dir().unwrap_or_default(),
        import_name: Input::new(),
        import_binary: true,
        choice: None,
        default_name: String::new(),
        git,
        status: notice,
        tree_cache: None,
        config_source,
        selected_options: Vec::new(),
        option_index: 0,
        options_touched: false,
    };
    st.refilter();
    if let Some(key) = preselect {
        if let Ok(r) = smart::resolve(cfg, key) {
            if let Some(pos) = st.hits.iter().position(|h| h.tpl.id == r.tpl.id) {
                st.selected = pos;
            }
        }
    }

    let started = Instant::now();
    loop {
        let phase = (started.elapsed().as_secs_f64() * 0.32) % 1.0;
        terminal.draw(|f| draw(f, &mut st, phase))?;
        if !event::poll(Duration::from_millis(70))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Ok(UiOutcome::Quit);
        }
        match st.stage {
            Stage::List => {
                if let Some(out) = handle_list_key(&mut st, key) {
                    return Ok(out);
                }
            }
            Stage::Options => handle_options_key(&mut st, key),
            Stage::Name => {
                if let Some(out) = handle_name_key(&mut st, key) {
                    return Ok(out);
                }
            }
            Stage::Folder => handle_folder_key(&mut st, key),
            Stage::Import => {
                if let Some(out) = handle_import_key(&mut st, key) {
                    return Ok(out);
                }
            }
        }
    }
}

fn handle_list_key(st: &mut State, key: KeyEvent) -> Option<UiOutcome> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let n = st.hits.len();
    match key.code {
        KeyCode::Esc => {
            if !st.query.is_empty() {
                st.query.clear();
                st.refilter();
                st.status = None;
            } else {
                return Some(UiOutcome::Quit);
            }
        }
        KeyCode::Left => st.switch_view(-1),
        KeyCode::Right => st.switch_view(1),
        KeyCode::Char('s') if ctrl => st.toggle_fav(),
        KeyCode::Char('l') if ctrl => st.cycle_lang(),
        KeyCode::Up => {
            if n > 0 {
                st.selected = if st.selected == 0 {
                    n - 1
                } else {
                    st.selected - 1
                };
            }
        }
        KeyCode::Down => {
            if n > 0 {
                st.selected = (st.selected + 1) % n;
            }
        }
        KeyCode::PageUp => {
            st.selected = st.selected.saturating_sub(8);
        }
        KeyCode::PageDown => {
            if n > 0 {
                st.selected = (st.selected + 8).min(n - 1);
            }
        }
        KeyCode::Home => st.selected = 0,
        KeyCode::End => {
            if n > 0 {
                st.selected = n - 1;
            }
        }
        KeyCode::F(2) => {
            st.stage = Stage::Folder;
            st.folder_input = Input::new();
            st.status = None;
        }
        KeyCode::F(3) => {
            let p = std::env::current_dir().unwrap_or_else(|_| st.base_dir.clone());
            let stem = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "template".to_string());
            let def = folder::read_meta(&p)
                .ok()
                .and_then(|m| m.name)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(stem);
            st.import_path = p;
            st.import_name = Input::new();
            for c in def.chars() {
                st.import_name.insert(c);
            }
            st.import_binary = true;
            st.stage = Stage::Import;
            st.status = None;
        }
        KeyCode::Backspace => {
            if !st.query.is_empty() {
                st.query.pop();
                st.status = None;
                st.refilter();
            }
        }
        KeyCode::Char('u') if ctrl => {
            st.query.clear();
            st.refilter();
        }
        KeyCode::Char(c) if !ctrl && !key.modifiers.contains(KeyModifiers::ALT) => {
            if !c.is_control() {
                st.query.push(c);
                st.status = None;
                st.refilter();
            }
        }
        KeyCode::Enter => {
            if let Some(t) = st.current() {
                let id = t.id.clone();
                st.default_name = default_name_for(t);
                st.choice = Some(Choice::Template(id));
                st.name_input = Input::new();
                st.selected_options = t
                    .options
                    .iter()
                    .filter(|o| o.default)
                    .map(|o| o.id.clone())
                    .collect();
                st.option_index = 0;
                st.options_touched = false;
                st.stage = if t.options.is_empty() {
                    Stage::Name
                } else {
                    Stage::Options
                };
                st.status = None;
            }
        }
        _ => {}
    }
    None
}

fn handle_options_key(st: &mut State, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('l') {
        st.cycle_lang();
        return;
    }
    let Some(tpl) = st.current() else { return };
    let ids: Vec<String> = tpl.options.iter().map(|o| o.id.clone()).collect();
    let n = ids.len();
    match key.code {
        KeyCode::Esc => {
            st.stage = Stage::List;
            st.status = None;
        }
        KeyCode::Up => {
            if n > 0 {
                st.option_index = if st.option_index == 0 {
                    n - 1
                } else {
                    st.option_index - 1
                };
            }
        }
        KeyCode::Down => {
            if n > 0 {
                st.option_index = (st.option_index + 1) % n;
            }
        }
        KeyCode::Char(' ') => {
            if let Some(id) = ids.get(st.option_index) {
                if let Some(pos) = st.selected_options.iter().position(|x| x == id) {
                    st.selected_options.remove(pos);
                } else {
                    st.selected_options.push(id.clone());
                }
                st.options_touched = true;
            }
        }
        KeyCode::Enter => {
            st.options_touched = true;
            st.stage = Stage::Name;
            st.status = None;
        }
        _ => {}
    }
}

fn handle_folder_key(st: &mut State, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('l') {
        st.cycle_lang();
        return;
    }
    match key.code {
        KeyCode::Esc => {
            st.stage = Stage::List;
            st.status = None;
        }
        KeyCode::Enter => {
            let raw = st.folder_input.text.trim().trim_matches('"').to_string();
            if raw.is_empty() {
                st.status = Some(t("tui.enter_folder").to_string());
                return;
            }
            let p = PathBuf::from(&raw);
            let p = if p.is_absolute() {
                p
            } else {
                std::env::current_dir().unwrap_or_default().join(&p)
            };
            if !p.is_dir() {
                st.status = Some(tf("tui.folder_missing", &[("p", p.display().to_string())]));
                return;
            }
            let meta = folder::read_meta(&p).unwrap_or_default();
            let stem = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "project".to_string());
            let def = meta.default_name.clone().unwrap_or_else(|| {
                let s = crate::vars::slugify(&stem);
                if s.is_empty() {
                    "my-project".to_string()
                } else {
                    format!("{s}-copy")
                }
            });
            st.default_name = def;
            st.choice = Some(Choice::Folder(p));
            st.name_input = Input::new();
            st.stage = Stage::Name;
            st.status = None;
        }
        KeyCode::Backspace => st.folder_input.backspace(),
        KeyCode::Delete => st.folder_input.delete(),
        KeyCode::Left => st.folder_input.left(),
        KeyCode::Right => st.folder_input.right(),
        KeyCode::Home => st.folder_input.pos = 0,
        KeyCode::End => st.folder_input.pos = st.folder_input.text.chars().count(),
        KeyCode::Char('u') if ctrl => st.folder_input.clear(),
        KeyCode::Char(c) if !ctrl && !c.is_control() => {
            st.folder_input.insert(c);
        }
        _ => {}
    }
}

fn handle_name_key(st: &mut State, key: KeyEvent) -> Option<UiOutcome> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('l') {
        st.cycle_lang();
        return None;
    }
    if ctrl && key.code == KeyCode::Char('g') {
        st.git = !st.git;
        return None;
    }
    match key.code {
        KeyCode::Esc => {
            st.stage = Stage::List;
            st.status = None;
        }
        KeyCode::Enter => {
            let name = if st.name_input.text.trim().is_empty() {
                st.default_name.clone()
            } else {
                st.name_input.text.trim().to_string()
            };
            if name.is_empty() {
                st.status = Some(t("tui.name_empty").to_string());
                return None;
            }
            if name.contains('/') || name.contains('\\') || name.contains(':') {
                st.status = Some(t("tui.name_invalid").to_string());
                return None;
            }
            if let Some(choice) = st.choice.clone() {
                let mut options = st.selected_options.clone();
                if st.options_touched && options.is_empty() {
                    options.push("none".to_string());
                }
                return Some(UiOutcome::Create {
                    choice,
                    name,
                    git: st.git,
                    options,
                });
            }
        }
        KeyCode::Backspace => st.name_input.backspace(),
        KeyCode::Delete => st.name_input.delete(),
        KeyCode::Left => st.name_input.left(),
        KeyCode::Right => st.name_input.right(),
        KeyCode::Home => st.name_input.pos = 0,
        KeyCode::End => st.name_input.pos = st.name_input.text.chars().count(),
        KeyCode::Char('u') if ctrl => st.name_input.clear(),
        KeyCode::Char(c) if !ctrl && !c.is_control() => {
            st.name_input.insert(c);
        }
        _ => {}
    }
    None
}

fn handle_import_key(st: &mut State, key: KeyEvent) -> Option<UiOutcome> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('l') {
        st.cycle_lang();
        return None;
    }
    if ctrl && key.code == KeyCode::Char('b') {
        st.import_binary = !st.import_binary;
        st.status = None;
        return None;
    }
    match key.code {
        KeyCode::Esc => {
            st.stage = Stage::List;
            st.status = None;
        }
        KeyCode::Enter => {
            let name = st.import_name.text.trim().to_string();
            if name.is_empty() {
                st.status = Some(t("tui.import_empty").to_string());
                return None;
            }
            if !st.import_path.is_dir() {
                st.status = Some(tf(
                    "tui.folder_missing",
                    &[("p", st.import_path.display().to_string())],
                ));
                return None;
            }
            let id = unique_template_id(&name, &st.import_path, st.cfg);
            let packed = folder::pack_folder(
                &st.import_path,
                Some(&id),
                Some(&name),
                false,
                st.import_binary,
                &[],
            );
            let report = match packed {
                Ok(r) => r,
                Err(e) => {
                    st.status = Some(tf("tui.import_failed", &[("e", format!("{e:#}"))]));
                    return None;
                }
            };
            let files = report.file_count;
            let template = report.template;
            if let Err(e) =
                folder::register_template(&template, &st.import_path.display().to_string())
            {
                st.status = Some(tf("tui.import_failed", &[("e", format!("{e:#}"))]));
                return None;
            }
            let message = tf(
                "tui.import_ok",
                &[
                    ("name", name),
                    ("id", template.id.clone()),
                    ("n", files.to_string()),
                ],
            );
            return Some(UiOutcome::Imported {
                template: Box::new(template),
                message,
            });
        }
        KeyCode::Backspace => st.import_name.backspace(),
        KeyCode::Delete => st.import_name.delete(),
        KeyCode::Left => st.import_name.left(),
        KeyCode::Right => st.import_name.right(),
        KeyCode::Home => st.import_name.pos = 0,
        KeyCode::End => st.import_name.pos = st.import_name.text.chars().count(),
        KeyCode::Char('u') if ctrl => st.import_name.clear(),
        KeyCode::Char(c) if !ctrl && !c.is_control() => {
            st.import_name.insert(c);
        }
        _ => {}
    }
    None
}

// ---------------------------------------------------------------- 绘制

fn draw(frame: &mut Frame, st: &mut State, phase: f64) {
    let area = frame.area();
    // 整屏背景
    frame.render_widget(
        Block::default().style(Style::default().bg(BG).fg(TEXT)),
        area,
    );
    if area.width < 58 || area.height < 13 {
        let msg = vec![
            Line::from(Span::styled(
                "✻ psqc",
                Style::default().fg(ACCENT_C).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(Span::styled(
                tf(
                    "tui.too_small",
                    &[
                        ("w", area.width.to_string()),
                        ("h", area.height.to_string()),
                    ],
                ),
                Style::default().fg(YELLOW),
            )),
        ];
        frame.render_widget(Paragraph::new(msg).wrap(Wrap { trim: true }), area);
        return;
    }
    match st.stage {
        Stage::List => draw_list(frame, area, st, phase),
        Stage::Options => draw_options(frame, area, st, phase),
        Stage::Name => draw_name(frame, area, st, phase),
        Stage::Folder => draw_folder(frame, area, st, phase),
        Stage::Import => draw_import(frame, area, st, phase),
    }
}

fn styled(s: impl Into<String>, color: Color) -> Span<'static> {
    Span::styled(s.into(), Style::default().fg(color))
}

fn bold_styled(s: impl Into<String>, color: Color) -> Span<'static> {
    Span::styled(
        s.into(),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )
}

/// 扫光文字（按字符插值颜色）
fn shimmer_spans(text: &str, phase: f64) -> Vec<Span<'static>> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len().max(1) as f64;
    let mut out = Vec::with_capacity(chars.len());
    for (i, ch) in chars.iter().enumerate() {
        let t = i as f64 / n;
        let mut d = (t - phase).abs();
        if d > 0.5 {
            d = 1.0 - d;
        }
        let k = (1.0 - d / 0.3).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let (r, g, b) = mix((34, 116, 126), ACCENT_LIGHT, k);
        out.push(Span::styled(
            ch.to_string(),
            Style::default()
                .fg(Color::Rgb(r, g, b))
                .add_modifier(Modifier::BOLD),
        ));
    }
    out
}

fn header_line(width: u16, right: String, phase: f64, subtitle: &str) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = vec![
        Span::raw(" "),
        bold_styled("✻ psqc", ACCENT_C),
        Span::raw(" "),
    ];
    spans.extend(shimmer_spans(subtitle, phase));
    let used = display_width(&format!(" ✻ psqc {subtitle}"));
    let right_w = display_width(&right);
    let gap = (width as usize).saturating_sub(used + right_w + 1);
    spans.push(Span::raw(" ".repeat(gap + 1)));
    spans.push(styled(right, MUTED));
    Line::from(spans)
}

fn draw_list(frame: &mut Frame, area: Rect, st: &mut State, phase: f64) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(area);
    let header_h = chunks[0];
    let tabs_h = chunks[1];
    let body = chunks[2];
    let footer_h = chunks[3];

    // 标题行
    let langs: std::collections::BTreeSet<&str> = st
        .cfg
        .templates
        .iter()
        .map(|t| t.language.as_str())
        .collect();
    let right = format!(
        "{} · {} ",
        tf(
            "tui.template_count",
            &[("n", st.cfg.templates.len().to_string())]
        ),
        tf("tui.lang_count", &[("n", langs.len().to_string())]),
    );
    frame.render_widget(
        Paragraph::new(header_line(
            area.width,
            right,
            phase,
            t("tui.project_generator"),
        )),
        header_h,
    );

    // 模式页签：← → 切换
    draw_tabs(frame, tabs_h, st, phase);

    // 搜索行
    let mut spans: Vec<Span<'static>> = vec![
        Span::raw(" "),
        bold_styled("❯ ", ACCENT_C),
        Span::styled(st.query.clone(), Style::default().fg(TEXT)),
        styled("▌", ACCENT_LIGHT_C),
    ];
    if st.query.is_empty() {
        spans.push(styled(format!("  {}", t("tui.search_hint")), MUTED));
    } else {
        spans.push(styled(
            format!(
                "   {}",
                tf("tui.matches", &[("n", st.hits.len().to_string())])
            ),
            MUTED,
        ));
    }
    let search_rect = Rect {
        x: body.x,
        y: body.y,
        width: body.width,
        height: 1,
    };
    frame.render_widget(Paragraph::new(Line::from(spans)), search_rect);

    let body2 = Rect {
        x: body.x,
        y: body.y + 2,
        width: body.width,
        height: body.height.saturating_sub(2),
    };
    if body2.height == 0 {
        return;
    }

    // 宽屏左右分栏，窄屏上下分栏
    let wide = body2.width >= 104;
    let (list_rect, prev_rect) = if wide {
        let lw = ((body2.width as u32 * 42) / 100).clamp(40, 60) as u16;
        let parts = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(lw), Constraint::Min(20)])
            .split(body2);
        (parts[0], parts[1])
    } else {
        let lh = ((body2.height as u32 * 52) / 100).max(4) as u16;
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(lh), Constraint::Min(3)])
            .split(body2);
        (parts[0], parts[1])
    };

    draw_list_pane(frame, list_rect, st, phase);
    draw_preview_pane(frame, prev_rect, st, wide);

    // 底部：按键提示 + 版本 / 更新提示
    let mut hints: Vec<Span<'static>> = vec![
        Span::raw(" "),
        styled("←→ ", ACCENT_C),
        styled(format!("{}  ", t("tui.mode")), MUTED),
        styled("↑↓ ", ACCENT_C),
        styled(format!("{}  ", t("tui.select")), MUTED),
        styled("Enter ", ACCENT_C),
        styled(format!("{}  ", t("tui.create")), MUTED),
        styled("F2 ", ACCENT_C),
        styled(format!("{}  ", t("tui.folder")), MUTED),
        styled("F3 ", ACCENT_C),
        styled(format!("{}  ", t("tui.import")), MUTED),
        styled("Ctrl+S ", ACCENT_C),
        styled(format!("{}  ", t("tui.fav")), MUTED),
        styled("Ctrl+L ", ACCENT_C),
        styled(format!("{}  ", t("tui.language")), MUTED),
        styled("Esc ", ACCENT_C),
        styled(
            if st.query.is_empty() {
                t("tui.quit")
            } else {
                t("tui.clear")
            },
            MUTED,
        ),
    ];
    let left_w: usize = hints.iter().map(|s| display_width(&s.content)).sum();
    let ver = format!("psqc v{}  ", crate::update::current());
    let upd = match crate::update::newer_cached() {
        Some(v) => tf("tui.update_available", &[("v", v.to_string())]),
        None => String::new(),
    };
    // 右侧优先显示操作反馈，没有反馈时显示版本 / 更新提示
    let (right_text, right_color) = match &st.status {
        Some(msg) => (format!("{msg}  "), ACCENT_LIGHT_C),
        None => (format!("{upd}{ver}"), MUTED),
    };
    let right_w = display_width(&right_text);
    let gap = (area.width as usize).saturating_sub(left_w + right_w);
    if gap > 0 {
        hints.push(Span::raw(" ".repeat(gap)));
        hints.push(styled(&right_text, right_color));
    }
    frame.render_widget(Paragraph::new(Line::from(hints)), footer_h);
}

/// 顶部模式页签
fn draw_tabs(frame: &mut Frame, rect: Rect, st: &State, phase: f64) {
    let counts = [st.cfg.templates.len(), st.favorites.len(), st.recent.len()];
    let views = [View::All, View::Fav, View::Recent];
    let mut spans: Vec<Span<'static>> = vec![Span::raw(" ")];
    for (i, v) in views.iter().enumerate() {
        let active = *v == st.view;
        let text = format!(" {} {} {} ", v.icon(), v.label(), counts[i]);
        if active {
            let pulse = 0.5 + 0.5 * ((phase * std::f64::consts::TAU).sin());
            let bg = mix((34, 116, 126), (56, 190, 200), pulse);
            spans.push(Span::styled(
                text,
                Style::default()
                    .fg(BG)
                    .bg(Color::Rgb(bg.0, bg.1, bg.2))
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(text, Style::default().fg(MUTED)));
        }
        spans.push(Span::raw(" "));
    }
    spans.push(styled(
        format!("   ← → {}", t("tui.mode")),
        Color::Rgb(70, 100, 106),
    ));
    frame.render_widget(Paragraph::new(Line::from(spans)), rect);
}

fn draw_list_pane(frame: &mut Frame, rect: Rect, st: &mut State, phase: f64) {
    let rows = rect.height as usize;
    if rows == 0 {
        return;
    }
    let n = st.hits.len();
    if n == 0 {
        let msg = vec![
            Line::from(""),
            Line::from(Span::styled(
                format!("  {}", t("tui.no_match")),
                Style::default().fg(YELLOW),
            )),
            Line::from(Span::styled(
                format!("  {}", t("tui.no_match_hint")),
                Style::default().fg(MUTED),
            )),
        ];
        frame.render_widget(Paragraph::new(msg), rect);
        return;
    }
    // 让选中项保持在可视区域内
    if st.selected < st.offset {
        st.offset = st.selected;
    }
    if st.selected >= st.offset + rows {
        st.offset = st.selected + 1 - rows;
    }
    let max_off = n.saturating_sub(rows);
    if st.offset > max_off {
        st.offset = max_off;
    }

    let id_w = st
        .cfg
        .templates
        .iter()
        .map(|t| t.id.chars().count())
        .max()
        .unwrap_or(12)
        .clamp(10, 20);
    let lang_w = st
        .cfg
        .templates
        .iter()
        .map(|t| t.language.chars().count())
        .max()
        .unwrap_or(8)
        .clamp(8, 12);
    let inner_w = rect.width as usize;

    let mut lines: Vec<Line<'static>> = Vec::with_capacity(rows);
    for row in 0..rows {
        let idx = st.offset + row;
        if idx >= n {
            break;
        }
        let t = st.hits[idx].tpl;
        let sel = idx == st.selected;
        let cursor = if sel { "▸ " } else { "  " };
        let id_txt = clip(&t.id, id_w);
        let id_pad = format!(
            "{}{}",
            id_txt,
            " ".repeat(id_w.saturating_sub(display_width(&id_txt)))
        );
        let show_lang = inner_w >= 34;
        let used_prefix = 2 + id_w + 2 + if show_lang { lang_w + 2 } else { 0 };
        let name_w = inner_w.saturating_sub(used_prefix + 1);
        let name_txt = clip(t.display_name(), name_w.max(4));
        let name_txt = if st.is_fav(&t.id) {
            format!("{name_txt} ★")
        } else {
            name_txt
        };

        let mut spans: Vec<Span<'static>> = Vec::new();
        if sel {
            let pulse = 0.5 + 0.5 * ((phase * std::f64::consts::TAU).sin());
            let cur_bg = PANEL_SEL;
            let cursor_fg = mix((56, 190, 200), (186, 244, 248), 1.0 - pulse * 0.5);
            spans.push(Span::styled(
                cursor,
                Style::default()
                    .fg(Color::Rgb(cursor_fg.0, cursor_fg.1, cursor_fg.2))
                    .bg(cur_bg)
                    .add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(
                format!("{id_pad}  "),
                Style::default()
                    .fg(ACCENT_LIGHT_C)
                    .bg(cur_bg)
                    .add_modifier(Modifier::BOLD),
            ));
            if show_lang {
                let lt = clip(&t.language, lang_w);
                let lp = format!(
                    "{}{}",
                    lt,
                    " ".repeat(lang_w.saturating_sub(display_width(&lt)))
                );
                spans.push(Span::styled(
                    format!("{lp}  "),
                    Style::default().fg(DIM_ACCENT_C).bg(cur_bg),
                ));
            }
            spans.push(Span::styled(
                format!(
                    "{name_txt}{}",
                    " ".repeat(inner_w.saturating_sub(used_prefix + display_width(&name_txt)))
                ),
                Style::default().fg(TEXT).bg(cur_bg),
            ));
        } else {
            spans.push(Span::raw("  "));
            spans.push(Span::styled(
                format!("{id_pad}  "),
                Style::default().fg(ACCENT_C),
            ));
            if show_lang {
                let lt = clip(&t.language, lang_w);
                let lp = format!(
                    "{}{}",
                    lt,
                    " ".repeat(lang_w.saturating_sub(display_width(&lt)))
                );
                spans.push(Span::styled(format!("{lp}  "), Style::default().fg(MUTED)));
            }
            spans.push(Span::styled(
                name_txt,
                Style::default().fg(Color::Rgb(176, 200, 205)),
            ));
        }
        lines.push(Line::from(spans));
    }
    frame.render_widget(Paragraph::new(Text::from(lines)), rect);
}

fn cached_tree<'a>(st: &'a mut State, t: &Template) -> &'a Vec<String> {
    let key = format!("{}|{}", t.id, default_name_for(t));
    let stale = st
        .tree_cache
        .as_ref()
        .map(|(k, _)| *k != key)
        .unwrap_or(true);
    if stale {
        let sample = default_name_for(t);
        let lines = match scaffold::Plan::build(
            t,
            &sample,
            Path::new("."),
            st.defaults,
            &[],
            &st.selected_options,
        ) {
            Ok(plan) => {
                let node = tree::build(&plan.all_paths());
                tree::render(&sample, &node, 400)
            }
            Err(e) => vec![tf("tui.preview_failed", &[("e", e.to_string())])],
        };
        st.tree_cache = Some((key, lines));
    }
    &st.tree_cache.as_ref().unwrap().1
}

fn draw_preview_pane(frame: &mut Frame, rect: Rect, st: &mut State, wide: bool) {
    if rect.height < 2 || rect.width < 12 {
        return;
    }
    let Some(t) = st.current() else {
        return;
    };
    let block = if wide {
        Block::default()
            .borders(Borders::LEFT)
            .border_style(Style::default().fg(Color::Rgb(38, 60, 66)))
            .padding(Padding::new(2, 1, 0, 0))
    } else {
        Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(Color::Rgb(38, 60, 66)))
            .padding(Padding::new(1, 1, 0, 0))
    };
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    if inner.height < 1 || inner.width < 8 {
        return;
    }
    let w = inner.width as usize;
    let mut lines: Vec<Line<'static>> = Vec::new();

    // 标题 + 语言 + 文件数
    lines.push(Line::from(vec![
        bold_styled(t.id.clone(), ACCENT_C),
        Span::raw("  "),
        styled(t.language.clone(), BLUE),
        styled(
            format!(
                "  ·  {}",
                tf(
                    "tui.files",
                    &[("n", (t.files.len() + t.binary_files.len()).to_string())]
                )
            ),
            MUTED,
        ),
    ]));
    lines.push(Line::from(bold_styled(t.display_name().to_string(), TEXT)));
    lines.push(Line::from(""));
    for l in wrap_plain(t.localized_description(), w) {
        lines.push(Line::from(styled(l, Color::Rgb(176, 200, 205))));
    }
    lines.push(Line::from(""));

    let mut meta: Vec<(&str, String)> = Vec::new();
    if !t.tags.is_empty() {
        meta.push((i18n::t("tui.tags"), t.tags.join(" · ")));
    }
    if !t.aliases.is_empty() {
        meta.push((i18n::t("tui.aliases"), t.aliases.join(", ")));
    }
    meta.push((i18n::t("tui.default_name"), default_name_for(t)));
    if !t.requires.is_empty() {
        meta.push((i18n::t("tui.requires"), t.requires.join(", ")));
    }
    for (k, v) in meta {
        let prefix = format!("{k}  ");
        let pw = display_width(&prefix);
        let wrapped = wrap_plain(&v, w.saturating_sub(pw).max(8));
        for (i, part) in wrapped.into_iter().enumerate() {
            if i == 0 {
                lines.push(Line::from(vec![
                    styled(prefix.clone(), MUTED),
                    styled(part, TEXT),
                ]));
            } else {
                lines.push(Line::from(vec![
                    Span::raw(" ".repeat(pw)),
                    styled(part, TEXT),
                ]));
            }
        }
    }

    lines.push(Line::from(styled("─".repeat(w), Color::Rgb(38, 60, 66))));
    lines.push(Line::from(styled(i18n::t("tui.structure"), ACCENT_C)));

    let remaining = inner.height as usize - lines.len().min(inner.height as usize);
    if remaining > 1 {
        let display_limit = remaining.saturating_sub(1);
        let tree_lines = cached_tree(st, t);
        let total = tree_lines.len();
        let limit = if total > display_limit {
            display_limit.saturating_sub(1)
        } else {
            total
        };
        for (i, raw) in tree_lines.iter().take(limit).enumerate() {
            lines.push(tree_line(raw, i == 0));
        }
        if total > limit {
            lines.push(Line::from(styled(
                tf(
                    "tui.more_lines",
                    &[("n", (total - limit).to_string()), ("id", t.id.clone())],
                ),
                MUTED,
            )));
        }
    }

    // 顶部对齐裁切
    let max_lines = inner.height as usize;
    if lines.len() > max_lines {
        lines.truncate(max_lines);
    }
    frame.render_widget(Paragraph::new(Text::from(lines)), inner);
}

fn tree_line(raw: &str, is_root: bool) -> Line<'static> {
    if is_root {
        return Line::from(bold_styled(raw.to_string(), ACCENT_C));
    }
    // 前缀形如 "├── " / "│   ├── " / "└── "
    let idx = raw.rfind("── ").map(|i| i + 3).unwrap_or(0);
    let (prefix, rest) = raw.split_at(idx);
    // 去掉目录尾部的 /
    let is_dir = rest.ends_with('/');
    let name = if is_dir {
        &rest[..rest.len() - 1]
    } else {
        rest
    };
    let name_style = if is_dir {
        Style::default().fg(BLUE).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(TEXT)
    };
    let suffix = if is_dir { "/" } else { "" };
    Line::from(vec![
        styled(prefix.to_string(), Color::Rgb(96, 130, 136)),
        Span::styled(name.to_string(), name_style),
        styled(suffix.to_string(), BLUE),
    ])
}

/// 按显示宽度换行（保留英文单词尽量完整）
fn wrap_plain(s: &str, width: usize) -> Vec<String> {
    let width = width.max(4);
    let mut out = Vec::new();
    for para in s.split('\n') {
        let mut cur = String::new();
        let mut cur_w = 0usize;
        for ch in para.chars() {
            let cw = crate::ui::char_width(ch);
            if cur_w + cw > width {
                out.push(std::mem::take(&mut cur));
                cur_w = 0;
            }
            if cur.is_empty() && ch == ' ' {
                continue;
            }
            cur.push(ch);
            cur_w += cw;
        }
        out.push(cur);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn draw_options(frame: &mut Frame, area: Rect, st: &State, phase: f64) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(6),
            Constraint::Length(1),
        ])
        .split(area);

    let tpl = match &st.choice {
        Some(Choice::Template(id)) => st.cfg.templates.iter().find(|t| &t.id == id),
        _ => None,
    };
    let Some(tpl) = tpl else { return };

    frame.render_widget(
        Paragraph::new(header_line(
            area.width,
            format!("{} ", t("tui.options")),
            phase,
            t("tui.project_generator"),
        )),
        chunks[0],
    );

    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled(tpl.id.clone(), ACCENT_C),
        styled("  ", MUTED),
        bold_styled(tpl.display_name().to_string(), TEXT),
    ]));
    lines.push(Line::from(vec![
        Span::raw("  "),
        styled(t("tui.options_hint"), MUTED),
    ]));
    lines.push(Line::from(""));

    let visible = chunks[1].height.saturating_sub(5) as usize;
    let n = tpl.options.len();
    let offset = if n > visible && visible > 0 {
        st.option_index
            .saturating_sub(visible.saturating_sub(1))
            .min(n - visible)
    } else {
        0
    };
    for (i, o) in tpl
        .options
        .iter()
        .enumerate()
        .skip(offset)
        .take(visible.max(1))
    {
        let active = i == st.option_index;
        let checked = st.selected_options.iter().any(|x| x == &o.id);
        let cursor = if active { "❯ " } else { "  " };
        let mut spans = vec![
            Span::raw("  "),
            styled(cursor, ACCENT_C),
            if checked {
                styled("[x] ", GREEN)
            } else {
                styled("[ ] ", MUTED)
            },
            if active {
                bold_styled(o.id.clone(), ACCENT_LIGHT_C)
            } else {
                styled(o.id.clone(), TEXT)
            },
            styled("  ", MUTED),
            if active {
                styled(o.display_name().to_string(), TEXT)
            } else {
                styled(o.display_name().to_string(), MUTED)
            },
        ];
        if o.default {
            spans.push(styled(
                format!("  [{}]", t("tui.option_default")),
                DIM_ACCENT_C,
            ));
        }
        let line = Line::from(spans);
        if active {
            lines.push(line.style(Style::default().bg(PANEL_SEL)));
        } else {
            lines.push(line);
        }
    }

    if let Some(o) = tpl.options.get(st.option_index) {
        lines.push(Line::from(""));
        if !o.localized_description().is_empty() {
            for l in wrap_plain(
                o.localized_description(),
                area.width.saturating_sub(8) as usize,
            )
            .into_iter()
            .take(3)
            {
                lines.push(Line::from(vec![
                    Span::raw("    "),
                    styled(l, Color::Rgb(176, 200, 205)),
                ]));
            }
        }
        if !o.requires.is_empty() {
            lines.push(Line::from(vec![
                Span::raw("    "),
                styled(format!("{} ", t("tui.requires")), MUTED),
                styled(o.requires.join(", "), YELLOW),
            ]));
        }
        for note in o.localized_notes().iter().take(2) {
            lines.push(Line::from(vec![
                Span::raw("    "),
                styled("· ", DIM_ACCENT_C),
                styled(note.clone(), MUTED),
            ]));
        }
    }

    frame.render_widget(
        Paragraph::new(Text::from(lines)).block(Block::default().padding(Padding::new(0, 2, 1, 0))),
        chunks[1],
    );

    let mut hints: Vec<Span<'static>> = vec![
        Span::raw(" "),
        styled("↑↓ ", ACCENT_C),
        styled(format!("{}  ", t("tui.select")), MUTED),
        styled("Space ", ACCENT_C),
        styled(format!("{}  ", t("tui.on")), MUTED),
        styled("Enter ", ACCENT_C),
        styled(format!("{}  ", t("tui.create_step")), MUTED),
        styled("Esc ", ACCENT_C),
        styled(format!("{}  ", t("tui.clear")), MUTED),
    ];
    let left_w: usize = hints.iter().map(|s| display_width(&s.content)).sum();
    let right = format!("psqc v{}  ", crate::update::current());
    let gap = (area.width as usize).saturating_sub(left_w + display_width(&right));
    if gap > 0 {
        hints.push(Span::raw(" ".repeat(gap)));
        hints.push(styled(right, MUTED));
    }
    frame.render_widget(Paragraph::new(Line::from(hints)), chunks[2]);
}

fn draw_name(frame: &mut Frame, area: Rect, st: &State, phase: f64) {
    let right = match &st.choice {
        Some(Choice::Template(_)) => t("tui.create_step").to_string(),
        Some(Choice::Folder(_)) => t("tui.folder_step").to_string(),
        None => String::new(),
    };
    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(header_line(
        area.width,
        right,
        phase,
        t("tui.project_generator"),
    ));
    lines.push(Line::from(""));
    lines.push(Line::from(""));

    match &st.choice {
        Some(Choice::Template(id)) => {
            let t = st.cfg.templates.iter().find(|t| &t.id == id);
            if let Some(t) = t {
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    bold_styled(t.id.clone(), ACCENT_C),
                    styled("  ", MUTED),
                    styled(t.language.clone(), BLUE),
                    styled("  ", MUTED),
                    bold_styled(t.display_name().to_string(), TEXT),
                ]));
                lines.push(Line::from(""));
                for l in wrap_plain(
                    t.localized_description(),
                    area.width.saturating_sub(4) as usize,
                )
                .into_iter()
                .take(4)
                {
                    lines.push(Line::from(vec![
                        styled("  ", MUTED),
                        styled(l, Color::Rgb(176, 200, 205)),
                    ]));
                }
            }
        }
        Some(Choice::Folder(p)) => {
            lines.push(Line::from(vec![
                Span::raw("  "),
                bold_styled(t("tui.folder_as_template"), ACCENT_C),
                styled("  ", MUTED),
                styled(p.display().to_string(), BLUE),
            ]));
            lines.push(Line::from(""));
            lines.push(Line::from(styled(
                format!("  {}", t("tui.folder_render_hint")),
                Color::Rgb(176, 200, 205),
            )));
        }
        None => {}
    }

    lines.push(Line::from(""));
    lines.push(Line::from(styled(
        "  ────────────────────────────────────────────",
        Color::Rgb(38, 60, 66),
    )));
    lines.push(Line::from(""));

    // 工程名输入
    let before: String = st.name_input.text.chars().take(st.name_input.pos).collect();
    let after: String = st.name_input.text.chars().skip(st.name_input.pos).collect();
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled(format!("{}  ", t("tui.name")), ACCENT_C),
        Span::styled(
            before,
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        styled("▌", ACCENT_LIGHT_C),
        Span::styled(after, Style::default().fg(TEXT)),
    ]));
    if st.name_input.text.is_empty() {
        lines.push(Line::from(vec![
            styled(format!("          {} ", t("tui.use_default")), MUTED),
            styled(st.default_name.clone(), TEXT),
            styled(format!(" {}", t("tui.enter_default")), MUTED),
        ]));
    } else {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(""));

    let final_name = if st.name_input.text.trim().is_empty() {
        st.default_name.clone()
    } else {
        st.name_input.text.trim().to_string()
    };
    let target = st.base_dir.join(&final_name);
    lines.push(Line::from(vec![
        Span::raw("  "),
        styled(format!("{}  ", t("tui.target_dir")), MUTED),
        styled(target.display().to_string(), BLUE),
    ]));
    lines.push(Line::from(vec![
        Span::raw("  "),
        styled(format!("{}  ", t("tui.git")), MUTED),
        if st.git {
            Span::styled(
                format!("Ctrl+G {}", t("tui.on")),
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(
                format!("Ctrl+G {}", t("tui.off")),
                Style::default().fg(MUTED),
            )
        },
    ]));
    if let Some(s) = &st.status {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("! ", Style::default().fg(YELLOW)),
            styled(s.clone(), YELLOW),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled("Enter", ACCENT_C),
        styled(format!(" {}   ", t("tui.create_btn")), MUTED),
        bold_styled("Ctrl+G", ACCENT_C),
        styled(format!(" {}   ", t("tui.toggle_git")), MUTED),
        bold_styled("Esc", ACCENT_C),
        styled(format!(" {}   ", t("tui.back")), MUTED),
        styled(t("tui.quit_hint"), MUTED),
    ]));

    // 放在一个垂直布局里，底部留空
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(lines.len() as u16), Constraint::Length(1)])
        .split(area);
    frame.render_widget(Paragraph::new(Text::from(lines)), chunks[0]);
}

fn draw_import(frame: &mut Frame, area: Rect, st: &State, phase: f64) {
    let mut lines: Vec<Line<'static>> = vec![
        header_line(
            area.width,
            t("tui.import").to_string(),
            phase,
            t("tui.project_generator"),
        ),
        Line::from(""),
        Line::from(""),
    ];
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled(
            clip(t("tui.import_title"), area.width.saturating_sub(4) as usize),
            TEXT,
        ),
    ]));
    for l in wrap_plain(t("tui.import_hint"), area.width.saturating_sub(4) as usize)
        .into_iter()
        .take(3)
    {
        lines.push(Line::from(vec![
            styled("  ", MUTED),
            styled(l, Color::Rgb(176, 200, 205)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled(format!("{}  ", t("tui.import_source")), ACCENT_C),
        styled(
            clip(
                &st.import_path.display().to_string(),
                area.width.saturating_sub(18) as usize,
            ),
            BLUE,
        ),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(""));

    let before: String = st
        .import_name
        .text
        .chars()
        .take(st.import_name.pos)
        .collect();
    let after: String = st
        .import_name
        .text
        .chars()
        .skip(st.import_name.pos)
        .collect();
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled(format!("{}  ", t("tui.import_name")), ACCENT_C),
        Span::styled(
            before,
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        styled("▌", ACCENT_LIGHT_C),
        Span::styled(after, Style::default().fg(TEXT)),
    ]));
    let name = st.import_name.text.trim();
    let preview_id = unique_template_id(name, &st.import_path, st.cfg);
    lines.push(Line::from(vec![
        styled("          id  ", MUTED),
        styled(
            clip(&preview_id, area.width.saturating_sub(16) as usize),
            DIM_ACCENT_C,
        ),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled("Ctrl+B", ACCENT_C),
        styled(format!(" {}  ", t("tui.import_binary")), MUTED),
        if st.import_binary {
            Span::styled(
                t("tui.on"),
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            )
        } else {
            styled(t("tui.off"), MUTED)
        },
    ]));
    if let Some(s) = &st.status {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("! ", Style::default().fg(YELLOW)),
            styled(s.clone(), YELLOW),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled("Enter", ACCENT_C),
        styled(format!(" {}   ", t("tui.import_save")), MUTED),
        bold_styled("Esc", ACCENT_C),
        styled(format!(" {}   ", t("tui.back")), MUTED),
        styled(t("tui.quit_hint"), MUTED),
    ]));
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(lines.len() as u16), Constraint::Length(1)])
        .split(area);
    frame.render_widget(Paragraph::new(Text::from(lines)), chunks[0]);
}

fn draw_folder(frame: &mut Frame, area: Rect, st: &State, phase: f64) {
    let mut lines: Vec<Line<'static>> = vec![
        header_line(
            area.width,
            t("tui.folder_as_template").to_string(),
            phase,
            t("tui.project_generator"),
        ),
        Line::from(""),
        Line::from(""),
    ];
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled(t("tui.folder_title"), TEXT),
    ]));
    lines.push(Line::from(styled(
        format!("  {}", t("tui.folder_scan_hint")),
        Color::Rgb(176, 200, 205),
    )));
    lines.push(Line::from(styled(
        format!("  {}", t("tui.folder_smart_hint")),
        Color::Rgb(176, 200, 205),
    )));
    lines.push(Line::from(styled(
        format!("  {}", t("tui.folder_meta_hint")),
        Color::Rgb(176, 200, 205),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(""));
    let before: String = st
        .folder_input
        .text
        .chars()
        .take(st.folder_input.pos)
        .collect();
    let after: String = st
        .folder_input
        .text
        .chars()
        .skip(st.folder_input.pos)
        .collect();
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled(format!("{}  ", t("tui.folder")), ACCENT_C),
        Span::styled(
            before,
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        styled("▌", ACCENT_LIGHT_C),
        Span::styled(after, Style::default().fg(TEXT)),
    ]));
    if st.folder_input.text.is_empty() {
        lines.push(Line::from(styled(
            format!("          {}", t("tui.folder_example")),
            MUTED,
        )));
    } else {
        lines.push(Line::from(""));
    }
    if let Some(s) = &st.status {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("! ", Style::default().fg(YELLOW)),
            styled(s.clone(), YELLOW),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        bold_styled("Enter", ACCENT_C),
        styled(format!(" {}   ", t("tui.next_step")), MUTED),
        bold_styled("Esc", ACCENT_C),
        styled(format!(" {}   ", t("tui.back")), MUTED),
        styled(t("tui.quit_hint"), MUTED),
    ]));
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(lines.len() as u16), Constraint::Length(1)])
        .split(area);
    frame.render_widget(Paragraph::new(Text::from(lines)), chunks[0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_plain_handles_cjk() {
        let lines = wrap_plain("中文换行测试中文换行测试", 8);
        assert!(lines.len() >= 2);
        for l in lines {
            assert!(display_width(&l) <= 8);
        }
    }

    #[test]
    fn input_editing() {
        let mut i = Input::new();
        for c in "abc".chars() {
            i.insert(c);
        }
        i.left();
        i.insert('X');
        assert_eq!(i.text, "abXc");
        i.backspace();
        assert_eq!(i.text, "abc");
        i.pos = 0;
        i.delete();
        assert_eq!(i.text, "bc");
    }

    #[test]
    fn import_id_is_sanitized_and_unique() {
        assert_eq!(id_file_stem("My.App+One"), "my-app-one");
        let base = format!("psqc-tui-test-{}", std::process::id());
        let mut cfg = Config::default();
        cfg.templates.push(Template {
            id: base.clone(),
            ..Default::default()
        });
        let got = unique_template_id(&base, Path::new("."), &cfg);
        assert_ne!(got, base);
        assert!(got.starts_with(&format!("{base}-")), "未追加后缀：{got}");
    }

    #[test]
    fn import_current_folder_registers_template() {
        let root = std::env::temp_dir().join(format!("psqc-import-test-{}", std::process::id()));
        let src = root.join("demo-src");
        let dest = root.join("templates");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(src.join("README.md"), "# hello\n").unwrap();

        let prev = std::env::var_os("PSQC_TEMPLATES_DIR");
        std::env::set_var("PSQC_TEMPLATES_DIR", &dest);

        let cfg = Config::default();
        let defaults = Defaults::from(&cfg.settings);
        let mut st = State {
            cfg: &cfg,
            defaults: &defaults,
            base_dir: root.clone(),
            query: String::new(),
            hits: Vec::new(),
            selected: 0,
            offset: 0,
            stage: Stage::Import,
            view: View::All,
            favorites: Vec::new(),
            recent: Vec::new(),
            name_input: Input::new(),
            folder_input: Input::new(),
            import_path: src,
            import_name: Input::new(),
            import_binary: false,
            choice: None,
            default_name: String::new(),
            git: false,
            status: None,
            tree_cache: None,
            config_source: None,
            selected_options: Vec::new(),
            option_index: 0,
            options_touched: false,
        };
        for c in "我的模板".chars() {
            st.import_name.insert(c);
        }
        let out = handle_import_key(&mut st, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .expect("应返回导入结果");
        match out {
            UiOutcome::Imported { template, message } => {
                assert_eq!(template.id, "wo-de-mo-ban");
                assert_eq!(template.name.as_deref(), Some("我的模板"));
                assert!(message.contains("wo-de-mo-ban"));
                assert!(dest.join("wo-de-mo-ban.toml").is_file());
            }
            other => panic!("意外的结果：{other:?}"),
        }

        match prev {
            Some(v) => std::env::set_var("PSQC_TEMPLATES_DIR", v),
            None => std::env::remove_var("PSQC_TEMPLATES_DIR"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn renders_in_selected_language() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let cfg = Config {
            settings: Default::default(),
            templates: vec![Template {
                id: "demo".into(),
                name: Some("Demo".into()),
                language: "Rust".into(),
                description: "demo template".into(),
                ..Default::default()
            }],
        };
        let defaults = Defaults::from(&cfg.settings);
        let mut st = State {
            cfg: &cfg,
            defaults: &defaults,
            base_dir: PathBuf::from("."),
            query: String::new(),
            hits: Vec::new(),
            selected: 0,
            offset: 0,
            stage: Stage::List,
            view: View::All,
            favorites: Vec::new(),
            recent: Vec::new(),
            name_input: Input::new(),
            folder_input: Input::new(),
            import_path: PathBuf::from("."),
            import_name: Input::new(),
            import_binary: true,
            choice: None,
            default_name: String::new(),
            git: false,
            status: None,
            tree_cache: None,
            config_source: None,
            selected_options: Vec::new(),
            option_index: 0,
            options_touched: false,
        };
        st.refilter();

        let render = |st: &mut State| {
            let backend = TestBackend::new(120, 30);
            let mut term = Terminal::new(backend).unwrap();
            term.draw(|f| draw(f, st, 0.0)).unwrap();
            term.backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        };

        i18n::set(i18n::Lang::En);
        let en = render(&mut st);
        assert!(en.contains("Templates"), "英文页签缺失：{en}");
        assert!(en.contains("ProjectGenerator"), "英文标题缺失：{en}");
        assert!(!en.contains("项目生成器"), "英文界面不应残留中文标题");

        i18n::set(i18n::Lang::Ja);
        let ja = render(&mut st);
        assert!(ja.contains("テンプレート"), "日文页签缺失：{ja}");
        assert!(ja.contains("プロジェクト生成"), "日文标题缺失：{ja}");

        i18n::set(i18n::Lang::Zh);
        st.stage = Stage::Import;
        for c in "demo".chars() {
            st.import_name.insert(c);
        }
        let import = render(&mut st);
        assert!(
            import.contains("把当前目录加入快速创建模板"),
            "导入页标题缺失：{import}"
        );
        assert!(
            import.contains("Ctrl+B"),
            "导入页二进制开关提示缺失：{import}"
        );

        i18n::set(i18n::Lang::Zh);
    }
}
