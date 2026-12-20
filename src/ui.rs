//! 终端输出、配色与动态效果基础（Claude Code 风格暖色主题）

use std::io::IsTerminal;

/// 终端颜色能力
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorLevel {
    None,
    #[allow(dead_code)]
    Ansi16,
    Ansi256,
    TrueColor,
}

/// Claude 品牌暖橙色
pub const ACCENT: (u8, u8, u8) = (56, 190, 200);
/// 高亮（shimmer 扫光）
pub const ACCENT_LIGHT: (u8, u8, u8) = (186, 244, 248);
const ACCENT_DARK: (u8, u8, u8) = (18, 104, 114);
const GREEN: (u8, u8, u8) = (86, 182, 110);
const RED: (u8, u8, u8) = (240, 100, 90);
const YELLOW: (u8, u8, u8) = (229, 192, 123);
const CYAN: (u8, u8, u8) = (110, 190, 210);
const MAGENTA: (u8, u8, u8) = (198, 146, 214);
const DIM: (u8, u8, u8) = (140, 136, 130);

#[derive(Debug, Clone, Copy)]
pub struct Ui {
    pub color: bool,
    pub level: ColorLevel,
}

impl Ui {
    pub fn new(no_color: bool) -> Self {
        let forced_off = no_color
            || std::env::var_os("NO_COLOR")
                .map(|v| !v.is_empty())
                .unwrap_or(false)
            || std::env::var("CLICOLOR").map(|v| v == "0").unwrap_or(false)
            || std::env::var("TERM").map(|v| v == "dumb").unwrap_or(false);
        if forced_off || !std::io::stdout().is_terminal() {
            return Self {
                color: false,
                level: ColorLevel::None,
            };
        }
        let level = if truecolor_supported() {
            ColorLevel::TrueColor
        } else {
            ColorLevel::Ansi256
        };
        Self { color: true, level }
    }

    /// 测试 / 非终端场景：无颜色
    #[cfg(test)]
    pub fn plain() -> Self {
        Self {
            color: false,
            level: ColorLevel::None,
        }
    }

    fn wrap(&self, code: &str, s: &str) -> String {
        if self.level == ColorLevel::None || s.is_empty() {
            s.to_string()
        } else {
            format!("\x1b[{code}m{s}\x1b[0m")
        }
    }

    pub fn bold(&self, s: &str) -> String {
        self.wrap("1", s)
    }
    pub fn dim(&self, s: &str) -> String {
        if !self.color {
            return s.to_string();
        }
        match self.level {
            ColorLevel::Ansi16 => self.wrap("2", s),
            _ => self.fg(DIM, s),
        }
    }
    pub fn red(&self, s: &str) -> String {
        match self.level {
            ColorLevel::None => s.to_string(),
            ColorLevel::Ansi16 => self.wrap("31", s),
            _ => self.fg(RED, s),
        }
    }
    pub fn green(&self, s: &str) -> String {
        match self.level {
            ColorLevel::None => s.to_string(),
            ColorLevel::Ansi16 => self.wrap("32", s),
            _ => self.fg(GREEN, s),
        }
    }
    pub fn yellow(&self, s: &str) -> String {
        match self.level {
            ColorLevel::None => s.to_string(),
            ColorLevel::Ansi16 => self.wrap("33", s),
            _ => self.fg(YELLOW, s),
        }
    }
    pub fn magenta(&self, s: &str) -> String {
        match self.level {
            ColorLevel::None => s.to_string(),
            ColorLevel::Ansi16 => self.wrap("35", s),
            _ => self.fg(MAGENTA, s),
        }
    }
    pub fn cyan(&self, s: &str) -> String {
        match self.level {
            ColorLevel::None => s.to_string(),
            ColorLevel::Ansi16 => self.wrap("36", s),
            _ => self.fg(CYAN, s),
        }
    }
    /// 主题暖橙
    pub fn accent(&self, s: &str) -> String {
        match self.level {
            ColorLevel::None => s.to_string(),
            ColorLevel::Ansi16 => self.wrap("36", s),
            _ => self.fg(ACCENT, s),
        }
    }
    pub fn accent_bold(&self, s: &str) -> String {
        match self.level {
            ColorLevel::None => s.to_string(),
            ColorLevel::Ansi16 => self.wrap("1;36", s),
            _ => format!("\x1b[1m{}\x1b[22m", self.fg(ACCENT, s)),
        }
    }
    fn fg(&self, rgb: (u8, u8, u8), s: &str) -> String {
        if !self.color || s.is_empty() {
            return s.to_string();
        }
        let (r, g, b) = rgb;
        match self.level {
            ColorLevel::None => s.to_string(),
            ColorLevel::Ansi16 => {
                let code = rgb_to_ansi16(r, g, b);
                format!("\x1b[{code}m{s}\x1b[0m")
            }
            ColorLevel::Ansi256 => {
                format!("\x1b[38;5;{}m{s}\x1b[0m", rgb_to_ansi256(r, g, b))
            }
            ColorLevel::TrueColor => format!("\x1b[38;2;{r};{g};{b}m{s}\x1b[0m"),
        }
    }

    /// Claude 风格的扫光渐变文字：phase 0..1 表示光带位置
    pub fn shimmer(&self, s: &str, phase: f64) -> String {
        if !self.color || s.is_empty() {
            return s.to_string();
        }
        let chars: Vec<char> = s.chars().collect();
        let n = chars.len().max(1) as f64;
        let phase = phase.rem_euclid(1.0);
        let mut out = String::new();
        for (i, ch) in chars.iter().enumerate() {
            let t = i as f64 / n;
            let mut d = (t - phase).abs();
            if d > 0.5 {
                d = 1.0 - d;
            }
            let k = (1.0 - d / 0.28).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k); // smoothstep
            let rgb = mix(ACCENT_DARK, ACCENT_LIGHT, k);
            // 空格不需要换色，避免多余转义
            if *ch == ' ' {
                out.push(' ');
            } else {
                out.push_str(&self.fg(rgb, &ch.to_string()));
            }
        }
        out
    }

    /// 进度条：█ 填充 + ░ 轨道，带扫光
    pub fn bar(&self, ratio: f64, width: usize, phase: f64) -> String {
        let ratio = ratio.clamp(0.0, 1.0);
        let width = width.max(4);
        let filled = (ratio * width as f64).round() as usize;
        let filled = filled.min(width);
        let mut out = String::new();
        for i in 0..width {
            if i < filled {
                let t = i as f64 / width as f64;
                let mut d = (t - phase.rem_euclid(1.0)).abs();
                if d > 0.5 {
                    d = 1.0 - d;
                }
                let k = (1.0 - d / 0.35).clamp(0.0, 1.0);
                let rgb = mix(ACCENT, ACCENT_LIGHT, k);
                out.push_str(&self.fg(rgb, "█"));
            } else {
                out.push_str(&self.dim("░"));
            }
        }
        out
    }

    /// ✓ 成功
    pub fn ok(&self, s: &str) -> String {
        format!("{} {s}", self.green("✓"))
    }
    /// ! 警告
    pub fn warn(&self, s: &str) -> String {
        format!("{} {s}", self.yellow("!"))
    }
    /// ✗ 失败
    pub fn err(&self, s: &str) -> String {
        format!("{} {s}", self.red("✗"))
    }
    /// › 列表项
    pub fn item(&self, s: &str) -> String {
        format!("{} {s}", self.accent("›"))
    }
    pub fn path(&self, s: &str) -> String {
        self.cyan(s)
    }
    /// 语言标签，如 [Java]
    pub fn lang(&self, s: &str) -> String {
        if s.trim().is_empty() {
            return String::new();
        }
        self.magenta(&format!("[{s}]"))
    }
    pub fn rule(&self, width: usize) -> String {
        self.dim(&"─".repeat(width))
    }
    /// Claude 标志性的 ✻
    pub fn star(&self) -> String {
        self.accent("✻")
    }
}

fn truecolor_supported() -> bool {
    if let Ok(ct) = std::env::var("COLORTERM") {
        let ct = ct.to_ascii_lowercase();
        if ct.contains("truecolor") || ct.contains("24bit") {
            return true;
        }
    }
    if let Ok(tp) = std::env::var("TERM_PROGRAM") {
        let tp = tp.to_ascii_lowercase();
        if ["iterm", "wezterm", "vscode", "ghostty", "kitty", "warp"]
            .iter()
            .any(|x| tp.contains(x))
        {
            return true;
        }
    }
    if let Ok(term) = std::env::var("TERM") {
        let term = term.to_ascii_lowercase();
        if [
            "kitty",
            "wezterm",
            "direct",
            "truecolor",
            "alacritty",
            "ghostty",
        ]
        .iter()
        .any(|x| term.contains(x))
        {
            return true;
        }
    }
    // Windows Terminal / 现代 conhost 均支持 24 位色
    cfg!(windows)
}

/// 线性插值
pub fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| {
        (x as f64 + (y as f64 - x as f64) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

/// 粗略映射到 16 色
fn rgb_to_ansi16(r: u8, g: u8, b: u8) -> &'static str {
    let _ = (r, g, b);
    "33"
}

/// 映射到 xterm 256 色（6x6x6 立方 + 灰阶取最近）
pub fn rgb_to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    let q = |v: u8| -> usize {
        let steps = [0u8, 95, 135, 175, 215, 255];
        let mut best = 0;
        let mut bd = u32::MAX;
        for (i, s) in steps.iter().enumerate() {
            let d = (*s as i32 - v as i32).unsigned_abs();
            if d < bd {
                bd = d;
                best = i;
            }
        }
        best
    };
    let (ri, gi, bi) = (q(r), q(g), q(b));
    let cube_idx = 16 + 36 * ri + 6 * gi + bi;
    let steps = [0i32, 95, 135, 175, 215, 255];
    let cr = steps[ri];
    let cg = steps[gi];
    let cb = steps[bi];
    let cube_dist = (cr - r as i32).pow(2) + (cg - g as i32).pow(2) + (cb - b as i32).pow(2);

    let gray_avg = (r as i32 + g as i32 + b as i32) / 3;
    let gi_idx = ((gray_avg - 8 + 5) / 10).clamp(0, 23) as usize;
    let gv = 8 + 10 * gi_idx as i32;
    let gray_dist = (gv - r as i32).pow(2) + (gv - g as i32).pow(2) + (gv - b as i32).pow(2);
    if gray_dist < cube_dist {
        (232 + gi_idx) as u8
    } else {
        cube_idx as u8
    }
}

/// 按显示宽度对齐（粗略按字符数，中文按 2 列估算）
pub fn pad(s: &str, width: usize) -> String {
    let w = display_width(s);
    if w >= width {
        s.to_string()
    } else {
        format!("{}{}", s, " ".repeat(width - w))
    }
}

/// 截断到显示宽度，超出则加省略号
pub fn clip(s: &str, width: usize) -> String {
    if display_width(s) <= width {
        return s.to_string();
    }
    if width <= 1 {
        return "…".to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        if display_width(&out) + char_width(c) > width - 1 {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

pub fn display_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

pub fn char_width(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x7F..0xA0).contains(&cp) {
        return 0;
    }
    if (0x1100..=0x115F).contains(&cp)
        || (0x2E80..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE30..=0xFE6F).contains(&cp)
        || (0xFF00..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x1F300..=0x1FAFF).contains(&cp)
    {
        2
    } else {
        1
    }
}

/// 去掉 ANSI 转义（测试 / 计算宽度用）
#[cfg(test)]
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi256_is_valid() {
        for (r, g, b) in [(0, 0, 0), (255, 255, 255), (217, 119, 87), (140, 136, 130)] {
            let i = rgb_to_ansi256(r, g, b);
            assert!((16..=255).contains(&i));
        }
    }

    #[test]
    fn clip_respects_width() {
        let c = clip("abcdefghij", 5);
        assert_eq!(display_width(&c), 5);
        let c = clip("中文中文中文", 5);
        assert!(display_width(&c) <= 5);
    }

    #[test]
    fn strip_removes_sgr() {
        let ui = Ui::plain();
        assert_eq!(ui.accent("x"), "x");
        let s = "\x1b[38;2;1;2;3mabc\x1b[0m";
        assert_eq!(strip_ansi(s), "abc");
    }
}
