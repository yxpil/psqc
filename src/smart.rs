//! 智能匹配：模糊搜索、中文同义词、拼写纠错、候选排序

use crate::model::{Config, Template};
use crate::vars::levenshtein;
use anyhow::{bail, Result};

#[derive(Debug, Clone)]
pub struct Hit<'a> {
    pub tpl: &'a Template,
    pub score: i32,
    pub reason: &'static str,
}

#[derive(Debug, Clone)]
pub struct Resolved<'a> {
    pub tpl: &'a Template,
    /// 不是精确/别名命中，而是由智能匹配自动选出的
    pub approx: bool,
    pub reason: &'static str,
}

/// 中文 / 口语查询词 → 模板关键词
fn synonyms(tok: &str) -> &'static [&'static str] {
    match tok {
        "前端" | "页面" | "界面" => &["frontend", "web", "react", "vue", "ui"],
        "后端" | "服务端" => &["backend", "api", "server", "service"],
        "全栈" => &["fullstack", "full-stack"],
        "桌面" | "客户端" => &["desktop", "electron", "tauri", "egui", "qt", "gui"],
        "移动" | "手机" | "安卓" => &["mobile", "android", "ios", "flutter", "react-native"],
        "小程序" => &["miniprogram", "wechat", "uni-app"],
        "游戏" => &["game", "godot", "bevy", "love2d", "pygame", "raylib"],
        "文档" | "手册" => &[
            "docs",
            "documentation",
            "vitepress",
            "docusaurus",
            "hugo",
            "mkdocs",
        ],
        "博客" | "个人网站" => &["blog", "hugo", "astro", "docusaurus"],
        "后台" | "管理后台" | "面板" => &["admin", "dashboard", "panel"],
        "接口" => &["api", "rest", "graphql", "grpc"],
        "微服务" => &["microservice", "cloud", "quarkus", "grpc"],
        "网站" | "网页" => &["web", "site", "static", "html"],
        "静态" => &["static", "html"],
        "机器学习" | "深度学习" | "人工智能" | "大模型" | "ai" => {
            &["ml", "pytorch", "llm", "ai", "agent"]
        }
        "数据" | "数据分析" | "数据科学" => &["data", "science", "jupyter", "dbt"],
        "爬虫" => &["crawler", "scraper"],
        "命令行" | "终端" | "脚本" => &["cli", "command", "shell", "console"],
        "库" | "组件库" => &["lib", "library", "component", "storybook"],
        "插件" => &["plugin", "extension", "obsidian"],
        "扩展" => &["extension", "plugin", "vscode", "chrome"],
        "部署" | "运维" | "基础设施" => &[
            "devops",
            "terraform",
            "ansible",
            "helm",
            "docker",
            "k8s",
            "kubernetes",
        ],
        "容器" => &["docker", "compose", "kubernetes", "helm"],
        "机器人" | "bot" => &["bot", "discord", "telegram"],
        "论文" | "排版" | "学术" => &["latex", "paper", "thesis"],
        "跨平台" => &["tauri", "flutter", "electron", "compose-multiplatform"],
        "云函数" | "边缘" | "无服务器" => &["serverless", "worker", "lambda", "edge"],
        "嵌入式" | "单片机" | "硬件" => &["embedded", "esp32", "arduino", "platformio"],
        "智能合约" | "区块链" | "web3" => &["solidity", "foundry", "contract", "web3"],
        "安卓app" => &["android", "compose"],
        "苹果" | "ios" => &["ios", "swiftui", "swift"],
        "跨端" => &["uni-app", "taro", "react-native", "flutter"],
        "pyqt" | "pyqt5" | "pyqt6" | "pyside" => &["pyside", "qt-python", "qt"],
        "qt" | "上位机" => &["qt", "pyside", "egui", "gui"],
        _ => &[],
    }
}

/// 查询里的口语停用词（中文按整词替换，英文按 token 过滤）
const STOP_ZH: &[&str] = &[
    "我想做一个",
    "我想做",
    "我想要",
    "我要做",
    "我要",
    "帮我",
    "请",
    "做一个",
    "做个",
    "做一个",
    "创建一个",
    "创建",
    "生成一个",
    "生成",
    "新建",
    "一个",
    "项目",
    "工程",
    "模板",
    "的",
    "用",
    "基于",
    "使用",
    "和",
    "与",
    "带",
    "版",
];
const STOP_EN: &[&str] = &[
    "a", "an", "the", "project", "template", "create", "make", "build", "for", "with", "new", "to",
    "in", "of", "and", "using", "app", "starter",
];

/// 归一化查询：小写、去标点、去口语停用词
pub fn query_tokens(query: &str) -> Vec<String> {
    let mut s = query.to_lowercase();
    for w in STOP_ZH {
        s = s.replace(w, " ");
    }
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '+' || c == '#' || c == '.' {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .filter(|t| !t.is_empty() && !STOP_EN.contains(t))
        .map(|t| t.trim_matches('.').to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

/// 分隔符：出现在这些字符之后视为「词首」
fn is_sep(c: char) -> bool {
    matches!(c, '-' | '_' | '.' | ' ' | '/' | '+' | '@')
}

/// fzf 风格模糊打分：紧凑度 + 连续命中 + 词首命中，返回 0..1
///
/// 和 `subsequence_score` 的区别：不只看跨度，还奖励「连着打中的一段」和
/// 「命中在词首」，所以 `vtreact` 会更偏向 `vite-react` 而不是 `react-native-app`。
fn fuzzy_rank(target: &str, tok: &str) -> Option<f64> {
    let tc: Vec<char> = target.chars().collect();
    let qc: Vec<char> = tok.chars().collect();
    if qc.len() < 2 || qc.len() > tc.len() {
        return None;
    }

    let mut ti = 0usize;
    let mut first: Option<usize> = None;
    let mut last = 0usize;
    let mut prev: Option<usize> = None;
    let mut consecutive = 0usize;
    let mut boundary = 0usize;

    for &q in &qc {
        let mut found = None;
        while ti < tc.len() {
            if tc[ti] == q {
                found = Some(ti);
                ti += 1;
                break;
            }
            ti += 1;
        }
        let pos = found?;

        if first.is_none() {
            first = Some(pos);
        }
        if let Some(p) = prev {
            if pos == p + 1 {
                consecutive += 1;
            }
        }
        if pos == 0 || is_sep(tc[pos - 1]) {
            boundary += 1;
        }
        prev = Some(pos);
        last = pos;
    }

    let span = (last - first.unwrap_or(0) + 1).max(1) as f64;
    let compact = (qc.len() as f64 / span).clamp(0.0, 1.0);
    let cons = if qc.len() > 1 {
        consecutive as f64 / (qc.len() - 1) as f64
    } else {
        0.0
    };
    let bnd = boundary as f64 / qc.len() as f64;

    Some((0.50 * compact + 0.30 * cons + 0.20 * bnd).clamp(0.0, 1.0))
}

/// 非 ASCII 词（中文）按字符二元组做无序相似度：解决「后台管理」搜「管理后台」
fn order_free_score(target: &str, tok: &str) -> i32 {
    fn grams(s: &str) -> Vec<(char, char)> {
        let cs: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
        cs.windows(2).map(|w| (w[0], w[1])).collect()
    }

    if tok.chars().count() < 3 || tok.is_ascii() {
        return 0;
    }

    let a = grams(tok);
    let b = grams(target);
    if a.is_empty() || b.is_empty() {
        return 0;
    }

    let mut used = vec![false; b.len()];
    let mut inter = 0usize;
    for g in &a {
        for (i, h) in b.iter().enumerate() {
            if !used[i] && g == h {
                used[i] = true;
                inter += 1;
                break;
            }
        }
    }

    // 查询词自身的二元组被覆盖的比例（比 Dice 更适合「短语出现在长句里」的情形）
    let coverage = inter as f64 / a.len() as f64;
    if coverage >= 0.50 {
        ((20.0 + 30.0 * coverage) as i32).min(50)
    } else {
        0
    }
}

/// 单个目标串与查询词的相似度（0..100）
fn match_str(target: &str, tok: &str) -> i32 {
    if target.is_empty() {
        return 0;
    }
    if target == tok {
        return 100;
    }
    if target.starts_with(tok) {
        return 72;
    }
    if target.contains(tok) {
        return 56;
    }
    // 英文拼写纠错：与整个目标串或其中的单词比较
    if tok.is_ascii() && tok.len() >= 4 {
        let mut best = 0;
        let words =
            std::iter::once(target).chain(target.split(|c: char| !c.is_ascii_alphanumeric()));
        for w in words {
            if w.len() >= 3 {
                let d = levenshtein(tok, w);
                let limit = if w.len() >= 5 { 2 } else { 1 };
                if d <= limit && d < tok.len() {
                    best = best.max(48 - 8 * d as i32);
                }
            }
        }
        // 拼写纠错与子序列模糊取较大值：vtreact 既像 react（插入 v），
        // 又是 vite-react 的高紧凑子序列，后者更该赢
        if tok.len() >= 3 {
            if let Some(f) = fuzzy_rank(target, tok) {
                if f >= 0.45 {
                    best = best.max(20 + (f * 40.0) as i32);
                }
            }
        }
        return best;
    } else if let Some(f) = fuzzy_rank(target, tok) {
        // 中文等非 ASCII：同样支持子序列（如「微服」→ microservice 的中文名）
        if f >= 0.6 {
            return 16 + (f * 24.0) as i32;
        }
    }
    0
}

/// 汇总模板所有语言的名称与描述，保证中文界面也能用英文关键词搜到
fn search_texts(t: &Template) -> (String, String) {
    let mut names = vec![t.display_name().to_string()];
    names.extend(
        t.i18n
            .values()
            .filter_map(|l| l.name.as_deref())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string),
    );
    let mut descs = vec![t.description.clone()];
    descs.extend(
        t.i18n
            .values()
            .map(|l| l.description.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string),
    );
    (
        names.join("\n").to_lowercase(),
        descs.join("\n").to_lowercase(),
    )
}

fn score_token(t: &Template, tok: &str) -> (i32, &'static str) {
    let id = t.id.to_lowercase();
    let (name, desc) = search_texts(t);
    let aliases: Vec<String> = t.aliases.iter().map(|a| a.to_lowercase()).collect();
    let lang = t.language.to_lowercase();
    let tags: Vec<String> = t.tags.iter().map(|s| s.to_lowercase()).collect();

    let mut best = (0i32, "");
    let consider = |score: i32, label: &'static str, best: &mut (i32, &'static str)| {
        if score > best.0 {
            *best = (score, label);
        }
    };

    consider(match_str(&id, tok), "ID", &mut best);
    for a in &aliases {
        consider(match_str(a, tok) * 97 / 100, "别名", &mut best);
    }
    consider(match_str(&name, tok) * 92 / 100, "名称", &mut best);
    if tags.iter().any(|x| x == tok) {
        consider(58, "标签", &mut best);
    } else if tags.iter().any(|x| x.contains(tok)) {
        consider(42, "标签", &mut best);
    }
    if lang == tok {
        consider(58, "语言", &mut best);
    } else if lang.contains(tok) {
        consider(40, "语言", &mut best);
    }
    if desc.contains(tok) {
        consider(16, "描述", &mut best);
    }
    // 中文语序无关模糊：「后台管理」也能命中「管理后台」
    consider(order_free_score(&name, tok), "名称", &mut best);
    consider(order_free_score(&desc, tok), "描述", &mut best);
    for tag in &tags {
        consider(order_free_score(tag, tok), "标签", &mut best);
    }
    // 文件名也可以搜（如 "Dockerfile"、"docker-compose"）
    if t.files.keys().any(|f| f.to_lowercase().contains(tok)) {
        consider(38, "文件", &mut best);
    }

    // 同义词 / 中文口语扩展
    for syn in synonyms(tok) {
        if syn == &tok {
            continue;
        }
        let (s, _) = score_token_raw(t, syn);
        consider(s * 62 / 100, "同类", &mut best);
    }
    best
}

/// 不带同义词扩展的原始打分（避免递归）
fn score_token_raw(t: &Template, tok: &str) -> (i32, &'static str) {
    let id = t.id.to_lowercase();
    let (name, desc) = search_texts(t);
    let aliases: Vec<String> = t.aliases.iter().map(|a| a.to_lowercase()).collect();
    let lang = t.language.to_lowercase();
    let tags: Vec<String> = t.tags.iter().map(|s| s.to_lowercase()).collect();
    let mut best = (0i32, "");
    let consider = |score: i32, label: &'static str, best: &mut (i32, &'static str)| {
        if score > best.0 {
            *best = (score, label);
        }
    };
    consider(match_str(&id, tok), "ID", &mut best);
    for a in &aliases {
        consider(match_str(a, tok) * 97 / 100, "别名", &mut best);
    }
    consider(match_str(&name, tok) * 92 / 100, "名称", &mut best);
    if tags.iter().any(|x| x == tok) {
        consider(58, "标签", &mut best);
    } else if tags.iter().any(|x| x.contains(tok)) {
        consider(42, "标签", &mut best);
    }
    if lang == tok {
        consider(58, "语言", &mut best);
    } else if lang.contains(tok) {
        consider(40, "语言", &mut best);
    }
    if desc.contains(tok) {
        consider(16, "描述", &mut best);
    }
    consider(order_free_score(&name, tok), "名称", &mut best);
    consider(order_free_score(&desc, tok), "描述", &mut best);
    for tag in &tags {
        consider(order_free_score(tag, tok), "标签", &mut best);
    }
    best
}

fn score_template<'a>(t: &'a Template, tokens: &[String]) -> Option<Hit<'a>> {
    if tokens.is_empty() {
        return Some(Hit {
            tpl: t,
            score: 0,
            reason: "全部",
        });
    }
    let mut total = 0i32;
    let mut best_label = "";
    let mut best_single = 0;
    for tok in tokens {
        let (s, label) = score_token(t, tok);
        if s <= 0 {
            return None;
        }
        total += s;
        if s > best_single {
            best_single = s;
            best_label = label;
        }
    }
    Some(Hit {
        tpl: t,
        score: total,
        reason: best_label,
    })
}

/// 强词必须全部命中；弱词只在命中时加一点分，不参与淘汰
fn score_template_mixed<'a>(
    t: &'a Template,
    required: &[String],
    optional: &[String],
) -> Option<Hit<'a>> {
    let mut hit = score_template(t, required)?;
    for tok in optional {
        let (s, _) = score_token(t, tok);
        if s > 0 {
            hit.score += (s / 3).min(12);
        }
    }
    Some(hit)
}

/// 放宽匹配：强词命中任意多个即可，按「命中词数、总分」排序
///
/// 只在严格 AND 无结果时兜底，所以「微服务 框架」不会因为语料里没有
/// 同时满足两个词的模板而整条查询归零。
fn score_template_relaxed<'a>(
    t: &'a Template,
    required: &[String],
    optional: &[String],
) -> Option<(usize, Hit<'a>)> {
    let mut matched = 0usize;
    let mut total = 0i32;
    let mut label = "";
    for tok in required {
        let (s, l) = score_token(t, tok);
        if s > 0 {
            matched += 1;
            total += s;
            if label.is_empty() {
                label = l;
            }
        }
    }
    for tok in optional {
        let (s, l) = score_token(t, tok);
        if s > 0 {
            matched += 1;
            total += (s / 3).min(12);
            if label.is_empty() {
                label = l;
            }
        }
    }
    if matched == 0 {
        return None;
    }
    Some((
        matched,
        Hit {
            tpl: t,
            score: total,
            reason: label,
        },
    ))
}

/// 全量搜索，按相关度降序（空查询返回全部，保持配置顺序）
///
/// 多词查询采用「软 AND」：在语料里有强命中（best ≥ 25）的词要求同时满足；
/// 泛词（如「框架」这类残留在描述里的词）只加分、不淘汰。若严格 AND 无结果，
/// 再退一步按「命中词数 → 总分」排序，保证模糊查询总有候选可看。
pub fn search<'a>(cfg: &'a Config, query: &str) -> Vec<Hit<'a>> {
    let tokens = query_tokens(query);
    let (required, optional): (Vec<String>, Vec<String>) = if tokens.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let bests: Vec<(String, i32)> = tokens
            .iter()
            .map(|tok| {
                let best = cfg
                    .templates
                    .iter()
                    .map(|t| score_token(t, tok).0)
                    .max()
                    .unwrap_or(0);
                (tok.clone(), best)
            })
            .collect();
        let top = bests.iter().map(|(_, s)| *s).max().unwrap_or(0);

        let mut required: Vec<String> = Vec::new();
        let mut optional: Vec<String> = Vec::new();
        for (tok, best) in bests {
            if best >= 25 || (best == top && required.is_empty()) {
                required.push(tok);
            } else {
                optional.push(tok);
            }
        }
        (required, optional)
    };

    let mut hits: Vec<Hit<'a>> = cfg
        .templates
        .iter()
        .filter_map(|t| score_template_mixed(t, &required, &optional))
        .collect();

    let mut relaxed_used = false;
    if hits.is_empty() && required.len() + optional.len() > 1 {
        let mut relaxed: Vec<(usize, Hit<'a>)> = cfg
            .templates
            .iter()
            .filter_map(|t| score_template_relaxed(t, &required, &optional))
            .collect();
        relaxed.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.score.cmp(&a.1.score))
                .then_with(|| a.1.tpl.id.cmp(&b.1.tpl.id))
        });
        hits = relaxed.into_iter().map(|(_, h)| h).collect();
        relaxed_used = true;
    }

    if !tokens.is_empty() && !relaxed_used {
        // 同分时短 id 优先（vite-react 比 react-native-app 更贴近「react」这类查询）
        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.tpl.id.len().cmp(&b.tpl.id.len()))
                .then_with(|| a.tpl.id.cmp(&b.tpl.id))
        });
    }
    hits
}

/// 精确命中：id > 别名 > 名称
pub fn exact<'a>(cfg: &'a Config, key: &str) -> Option<&'a Template> {
    let kl = key.trim().to_lowercase();
    if kl.is_empty() {
        return None;
    }
    cfg.templates
        .iter()
        .find(|t| t.id.eq_ignore_ascii_case(&kl))
        .or_else(|| {
            cfg.templates
                .iter()
                .find(|t| t.aliases.iter().any(|a| a.eq_ignore_ascii_case(&kl)))
        })
        .or_else(|| {
            cfg.templates
                .iter()
                .find(|t| t.display_name().eq_ignore_ascii_case(&kl))
        })
}

/// 解析模板名：精确 → 唯一前缀 → 智能模糊（唯一或明显领先时自动选定）→ 报错并给出候选
pub fn resolve<'a>(cfg: &'a Config, key: &str) -> Result<Resolved<'a>> {
    let k = key.trim();
    if k.is_empty() {
        bail!("模板名不能为空");
    }
    let kl = k.to_lowercase();

    // 1) 精确：id > 别名 > 名称
    if let Some(t) = exact(cfg, &kl) {
        let reason = if t.id.eq_ignore_ascii_case(&kl) {
            "ID"
        } else if t.aliases.iter().any(|a| a.eq_ignore_ascii_case(&kl)) {
            "别名"
        } else {
            "名称"
        };
        return Ok(Resolved {
            tpl: t,
            approx: false,
            reason,
        });
    }

    // 2) 唯一前缀
    let prefix: Vec<&Template> = cfg
        .templates
        .iter()
        .filter(|t| {
            t.id.to_lowercase().starts_with(&kl)
                || t.aliases.iter().any(|a| a.to_lowercase().starts_with(&kl))
        })
        .collect();
    if prefix.len() == 1 {
        return Ok(Resolved {
            tpl: prefix[0],
            approx: false,
            reason: "前缀",
        });
    }
    if prefix.len() > 1 {
        let names: Vec<String> = prefix
            .iter()
            .take(8)
            .map(|t| format!("{}（{}）", t.id, t.display_name()))
            .collect();
        bail!(
            "模板名「{key}」有多个候选：\n      {}",
            names.join("\n      ")
        );
    }

    // 3) 智能模糊匹配
    let hits = search(cfg, k);
    if hits.is_empty() {
        // 拼写建议：对全部 id / 别名做编辑距离扫描
        let mut near: Vec<(usize, &str)> = Vec::new();
        for t in &cfg.templates {
            let mut best = levenshtein(&kl, &t.id.to_lowercase());
            for a in &t.aliases {
                best = best.min(levenshtein(&kl, &a.to_lowercase()));
            }
            near.push((best, t.id.as_str()));
        }
        near.sort();
        let hints: Vec<String> = near
            .iter()
            .filter(|(d, _)| *d <= 3 || !k.is_ascii())
            .take(5)
            .map(|(d, id)| format!("{id}（差 {d} 步）"))
            .collect();
        let hint = if hints.is_empty() {
            "试试 `psqc search <关键词>` 或 `psqc ui` 浏览全部模板".to_string()
        } else {
            format!("你是不是想找：{}", hints.join("、"))
        };
        bail!("未知模板：{key}\n      提示：{hint}");
    }

    let top = &hits[0];
    let second = hits.get(1).map(|h| h.score).unwrap_or(0);
    let unique = hits.len() == 1;
    let strong = top.score >= 58;
    let clear_lead = top.score - second >= 24;
    let typo_auto = unique && top.score >= 30 && k.chars().count() >= 4;
    // 模糊命中且明显领先：如 vtreact → vite-react（44 分，第二名 32）
    let fuzzy_lead = top.score >= 36 && top.score - second >= 10;

    if (strong && (unique || clear_lead)) || typo_auto || (unique && top.score >= 22) || fuzzy_lead
    {
        return Ok(Resolved {
            tpl: top.tpl,
            approx: true,
            reason: top.reason,
        });
    }

    let mut msg = format!("模板名「{key}」不够明确，匹配到多个候选：");
    for h in hits.iter().take(6) {
        msg.push_str(&format!(
            "\n      {:<18} {:<12} {}  · {}",
            h.tpl.id,
            h.tpl.language,
            crate::ui::clip(h.tpl.display_name(), 40),
            h.reason
        ));
    }
    msg.push_str("\n      请写更完整的名字，或用 `psqc ui` 交互选择");
    bail!("{msg}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Template;

    fn tpl(id: &str, lang: &str, tags: &[&str], desc: &str, aliases: &[&str]) -> Template {
        Template {
            id: id.into(),
            language: lang.into(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            description: desc.into(),
            aliases: aliases.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    fn demo_cfg() -> Config {
        Config {
            templates: vec![
                tpl(
                    "vite-react",
                    "TypeScript",
                    &["frontend", "react"],
                    "React 18 + Vite",
                    &["react"],
                ),
                tpl(
                    "flask",
                    "Python",
                    &["backend", "web"],
                    "Flask Web 应用",
                    &["py-flask"],
                ),
                tpl(
                    "rust-cli",
                    "Rust",
                    &["cli", "rust"],
                    "Rust 命令行工具",
                    &["rust"],
                ),
                tpl(
                    "godot-game",
                    "GDScript",
                    &["game"],
                    "Godot 游戏",
                    &["godot"],
                ),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn tokens_strip_filler() {
        assert_eq!(query_tokens("我想做一个 react 项目"), vec!["react"]);
        assert_eq!(query_tokens("前端"), vec!["前端"]);
        assert_eq!(query_tokens("  Rust   CLI "), vec!["rust", "cli"]);
    }

    #[test]
    fn exact_and_typo() {
        let cfg = demo_cfg();
        assert_eq!(resolve(&cfg, "react").unwrap().tpl.id, "vite-react");
        let r = resolve(&cfg, "raect").unwrap();
        assert_eq!(r.tpl.id, "vite-react");
        assert!(r.approx);
    }

    #[test]
    fn chinese_synonym() {
        let cfg = demo_cfg();
        let hits = search(&cfg, "游戏");
        assert_eq!(hits[0].tpl.id, "godot-game");
        let hits = search(&cfg, "后端");
        assert!(hits.iter().any(|h| h.tpl.id == "flask"));
    }

    #[test]
    fn fuzzy_prefers_compact_match() {
        let cfg = demo_cfg();
        // vtreact 两边都能命中，但 vite-react 更紧凑、更靠词首，应排第一
        let hits = search(&cfg, "vtreact");
        assert_eq!(hits[0].tpl.id, "vite-react");
        assert!(resolve(&cfg, "vtreact").unwrap().approx);
    }

    #[test]
    fn chinese_word_order_insensitive() {
        let cfg = Config {
            templates: vec![tpl(
                "admin-panel",
                "TypeScript",
                &["admin"],
                "管理后台面板：用户、权限、审计",
                &[],
            )],
            ..Default::default()
        };
        let hits = search(&cfg, "后台管理");
        assert_eq!(hits.first().map(|h| h.tpl.id.as_str()), Some("admin-panel"));
    }

    #[test]
    fn weak_token_does_not_kill_results() {
        let cfg = demo_cfg();
        // 「框架」在任何模板里都没有强命中，应被忽略而不是让整条查询归零
        let hits = search(&cfg, "游戏 框架");
        assert_eq!(hits.first().map(|h| h.tpl.id.as_str()), Some("godot-game"));
    }

    #[test]
    fn ambiguous_lists_candidates() {
        let cfg = demo_cfg();
        // 单字符前缀命中多个模板，必须报错并给出候选
        assert!(resolve(&cfg, "a").is_err());
        assert_eq!(resolve(&cfg, "vit").unwrap().tpl.id, "vite-react");
        assert_eq!(exact(&cfg, "react").unwrap().id, "vite-react");
    }
}
