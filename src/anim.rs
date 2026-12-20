//! 终端动态效果：Claude Code 风格 ✻ 旋转、扫光渐变、进度条、逐行浮现

use crate::ui::{clip, display_width, Ui};
use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

/// Claude Code 风格旋转帧
const FRAMES: [&str; 8] = ["·", "✢", "✳", "✶", "✻", "✽", "✻", "✶"];

/// 是否启用动画：必须是交互终端、有颜色、未传 --no-anim、未设置 PSQC_NO_ANIM / CI
pub fn enabled(no_anim: bool) -> bool {
    if no_anim {
        return false;
    }
    if std::env::var_os("PSQC_NO_ANIM").is_some() {
        return false;
    }
    if std::env::var("CI")
        .map(|v| !v.is_empty() && v != "0" && v != "false")
        .unwrap_or(false)
    {
        return false;
    }
    if std::env::var("TERM").map(|v| v == "dumb").unwrap_or(false) {
        return false;
    }
    std::io::stdout().is_terminal() && Ui::new(false).color
}

fn out(s: &str) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(s.as_bytes());
    let _ = o.flush();
}

fn term_cols() -> usize {
    crossterm::terminal::size()
        .map(|(w, _)| w as usize)
        .unwrap_or(100)
}

fn frame_char(tick: u64) -> &'static str {
    FRAMES[(tick as usize) % FRAMES.len()]
}

/// 播放一段单行动画：draw(phase) 返回整行内容（含样式）。结束后光标停在行首同一行，由调用方决定是否换行。
pub fn play_line(duration_ms: u64, frame_ms: u64, mut draw: impl FnMut(f64, u64) -> String) -> u64 {
    let started = Instant::now();
    let total = Duration::from_millis(duration_ms.max(1));
    let frame = Duration::from_millis(frame_ms.max(8));
    let mut tick = 0u64;
    loop {
        let el = started.elapsed();
        let p = (el.as_secs_f64() / total.as_secs_f64()).min(1.0);
        let line = draw(p, tick);
        out(&format!("\r\x1b[2K{line}"));
        if el >= total {
            break;
        }
        tick += 1;
        let sleep = frame.min(total.saturating_sub(el));
        if !sleep.is_zero() {
            std::thread::sleep(sleep);
        }
    }
    tick
}

/// 清空当前行并回到行首
pub fn clear_line() {
    out("\r\x1b[2K");
}

/// 逐行浮现目录树（总时长受控，非动画模式直接全部打印）
pub fn reveal_lines(lines: &[String], budget_ms: u64, animate: bool) {
    if !animate || lines.len() <= 1 {
        for l in lines {
            println!("  {l}");
        }
        return;
    }
    let step = Duration::from_millis(budget_ms.max(40) / lines.len() as u64);
    let started = Instant::now();
    for (i, l) in lines.iter().enumerate() {
        println!("  {l}");
        let _ = std::io::stdout().flush();
        if i + 1 < lines.len() {
            let target = step * (i as u32 + 1);
            let el = started.elapsed();
            if target > el {
                std::thread::sleep(target - el);
            }
        }
    }
}

/// 文件写入进度条（单行原地刷新）
pub struct Progress<'a> {
    ui: &'a Ui,
    total: usize,
    done: usize,
    label: String,
    started: Instant,
    min_dur: Duration,
    shown: f64,
    tick: u64,
    last_frame: Instant,
    drawn: bool,
    cleared: bool,
    animate: bool,
}

impl<'a> Progress<'a> {
    pub fn new(ui: &'a Ui, total: usize, min_ms: u64, animate: bool) -> Self {
        let mut p = Self {
            ui,
            total: total.max(1),
            done: 0,
            label: "准备写入…".to_string(),
            started: Instant::now(),
            min_dur: Duration::from_millis(min_ms),
            shown: 0.0,
            tick: 0,
            last_frame: Instant::now() - Duration::from_secs(1),
            drawn: false,
            cleared: false,
            animate,
        };
        p.render(0.0);
        p
    }

    /// 回调：已完成 done 个，当前处理 label
    pub fn advance(&mut self, done: usize, label: &str) {
        self.done = done.min(self.total);
        self.label = label.to_string();
        if !self.animate {
            return;
        }
        let frame_gap = Duration::from_millis(50);
        if self.last_frame.elapsed() >= frame_gap {
            self.render(0.0);
        }
    }

    fn render(&mut self, extra: f64) {
        if !self.animate {
            return;
        }
        self.drawn = true;
        self.last_frame = Instant::now();
        let cols = term_cols().saturating_sub(1);
        let real = self.done as f64 / self.total as f64;
        let shown = (real.max(self.shown) + extra).clamp(0.0, 1.0);
        if extra == 0.0 {
            self.shown = shown;
        }
        let el = self.started.elapsed().as_secs_f64();
        let spin = self.ui.accent(frame_char(self.tick));
        let pct = format!("{:>3.0}%", shown * 100.0);
        let count = format!("{}/{}", self.done, self.total);

        let bar_w = if cols >= 76 {
            24
        } else if cols >= 54 {
            14
        } else {
            8
        };
        // 固定部分宽度：2 空格 + spinner(1) + 空格 + bar + 空格 + pct(4) + 空格 + count + 空格 + 时间 + 空格
        let time = format!("{el:.1}s");
        let fixed =
            2 + 1 + 1 + bar_w + 1 + 4 + 1 + display_width(&count) + 1 + display_width(&time) + 2;
        let label_w = cols.saturating_sub(fixed);
        let label = if label_w >= 6 {
            clip(&self.label, label_w)
        } else {
            String::new()
        };
        let bar = self.ui.bar(shown, bar_w, self.tick as f64 * 0.04);
        let mut line = format!(
            "  {spin} {bar} {} {} {} {}",
            self.ui.accent_bold(&pct),
            self.ui.dim(&count),
            self.ui.dim(&time),
            self.ui.cyan(&label),
        );
        // 极端窄终端兜底截断（按纯文本宽度近似，不截断转义）
        if cols < 30 {
            line = format!(
                "  {spin} {} {}",
                self.ui.accent_bold(&pct),
                self.ui.dim(&time)
            );
        }
        out(&format!("\r\x1b[2K{line}"));
    }

    /// 播放收尾动画到 100%，清空进度行，返回真实耗时（毫秒）
    pub fn finish(mut self) -> u128 {
        let real_ms = self.started.elapsed().as_millis();
        if self.animate && !self.cleared {
            // 先把真实进度推上来
            self.tick += 1;
            self.render(0.0);
            let remaining = self.min_dur.saturating_sub(self.started.elapsed());
            if !remaining.is_zero() {
                let start_shown = self.shown;
                let start = Instant::now();
                loop {
                    let p = (start.elapsed().as_secs_f64() / remaining.as_secs_f64()).min(1.0);
                    let eased = 1.0 - (1.0 - p).powi(3);
                    let shown = start_shown + (1.0 - start_shown) * eased;
                    self.shown = shown;
                    self.done = ((shown * self.total as f64).round() as usize).min(self.total);
                    self.tick += 1;
                    self.label = if p < 1.0 {
                        "写入中…".to_string()
                    } else {
                        "完成".to_string()
                    };
                    self.render(0.0);
                    if p >= 1.0 {
                        break;
                    }
                    let sleep =
                        Duration::from_millis(16).min(remaining.saturating_sub(start.elapsed()));
                    if !sleep.is_zero() {
                        std::thread::sleep(sleep);
                    }
                }
            } else {
                self.shown = 1.0;
                self.done = self.total;
                self.render(0.0);
            }
            clear_line();
            self.cleared = true;
        }
        real_ms
    }
}

impl Drop for Progress<'_> {
    fn drop(&mut self) {
        if self.drawn && !self.cleared {
            clear_line();
        }
    }
}

/// 根据模板 id 稳定地挑一个「烘焙」动词，增加一点 Claude 式的小趣味
pub fn baked_verb(id: &str) -> &'static str {
    const VERBS: [&str; 8] = [
        "烘焙", "编织", "酿造", "打磨", "拼装", "雕琢", "锻造", "揉捏",
    ];
    let mut h: u64 = 1469598103934665603;
    for b in id.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    VERBS[(h % VERBS.len() as u64) as usize]
}
