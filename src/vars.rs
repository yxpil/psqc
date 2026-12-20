//! 变量系统：工程名派生（含中文转拼音）+ 本地日期时间 + 占位符替换

use crate::model::{Defaults, Template};
use anyhow::{bail, Result};
use chrono::Local;
use pinyin::ToPinyin;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone)]
pub struct Vars {
    map: BTreeMap<String, String>,
}

impl Vars {
    pub fn build(
        name: &str,
        tpl: &Template,
        d: &Defaults,
        extra: &[(String, String)],
    ) -> Result<Self> {
        let name = name.trim();
        if name.is_empty() {
            bail!("工程名不能为空");
        }
        let slug = slugify(name);
        if slug.is_empty() {
            bail!("工程名 {name:?} 无法转换为合法标识符，请使用字母、数字、汉字、- 或 _");
        }
        let snake = slug.replace('-', "_");
        let pascal = pascal_case(name);
        let camel = {
            let mut c = pascal.chars();
            match c.next() {
                Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        };
        let pkg_seg = slug.replace('-', "");
        let package = format!("{}.{}", d.group, pkg_seg);
        let package_path = package.replace('.', "/");

        let now = Local::now();
        let year = now.format("%Y").to_string();
        let date = now.format("%Y-%m-%d").to_string();
        let time = now.format("%H:%M:%S").to_string();
        let datetime = now.format("%Y-%m-%d %H:%M:%S").to_string();
        let timestamp = now.timestamp().to_string();

        let author_slug = slugify(&d.author);
        let email = if d.email.trim().is_empty() {
            if author_slug.is_empty() {
                "dev@example.com".to_string()
            } else {
                format!("{author_slug}@example.com")
            }
        } else {
            d.email.clone()
        };

        let mut map = BTreeMap::new();
        let mut put = |k: &str, v: String| {
            map.insert(k.to_string(), v);
        };
        put("project_name", name.to_string());
        put("name", name.to_string());
        put("slug", slug.clone());
        put("artifact_id", slug.clone());
        put("snake", snake.clone());
        put("snake_case", snake.clone());
        put("snake_upper", snake.to_uppercase());
        put("module_name", snake.clone());
        put("pascal", pascal.clone());
        put("pascal_case", pascal.clone());
        put("camel", camel.clone());
        put("camel_case", camel.clone());
        put("package", package.clone());
        put("package_name", package.clone());
        put("package_path", package_path.clone());
        put("group", d.group.clone());
        put("author", d.author.clone());
        put("author_ascii", title_name(&d.author));
        put("author_slug", author_slug.clone());
        put("email", email);
        put("license", d.license.clone());
        put("version", d.version.clone());
        put("year", year);
        put("date", date);
        put("time", time);
        put("datetime", datetime);
        put("timestamp", timestamp);
        put("template", tpl.id.clone());
        // 工程描述：--desc 或 --var description=... 可覆盖，默认用模板自带的描述
        put("description", tpl.localized_description().to_string());
        put("desc", tpl.localized_description().to_string());

        for (k, v) in extra {
            if k.trim().is_empty() {
                bail!("--var 的 key 不能为空（格式 KEY=VALUE）");
            }
            map.insert(k.trim().to_string(), v.clone());
        }

        // --var author=张三 时，同步生成对应的拼音 / ASCII 形式
        if let Some(a) = extra
            .iter()
            .find(|(k, _)| k.trim() == "author")
            .map(|(_, v)| v.clone())
        {
            let ascii = title_name(&a);
            let slug = slugify(&a);
            if !slug.is_empty() {
                if !extra.iter().any(|(k, _)| k.trim() == "author_ascii") {
                    map.insert("author_ascii".to_string(), ascii);
                }
                if !extra.iter().any(|(k, _)| k.trim() == "author_slug") {
                    map.insert("author_slug".to_string(), slug.clone());
                }
                if d.email.trim().is_empty() && !extra.iter().any(|(k, _)| k.trim() == "email") {
                    map.insert("email".to_string(), format!("{slug}@example.com"));
                }
            }
        }

        Ok(Self { map })
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(|s| s.as_str())
    }

    /// 找最接近的已定义变量（编辑距离 1，避免把 Jinja 的 title 误判成 time）
    pub fn suggest(&self, key: &str) -> Option<&str> {
        let needle = key.to_ascii_lowercase();
        let mut best: Option<(usize, &str)> = None;
        for k in self.map.keys() {
            let d = levenshtein(&needle, &k.to_ascii_lowercase());
            if d <= 1 && best.map(|(bd, _)| d < bd).unwrap_or(true) {
                best = Some((d, k.as_str()));
            }
        }
        best.map(|(_, k)| k)
    }

    /// 替换 {{key}}；未知占位符原样保留并记录
    pub fn render(&self, input: &str, unknown: &mut BTreeSet<String>) -> String {
        let mut out = String::with_capacity(input.len() + 32);
        let bytes = input.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'{' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                if let Some(end) = input[i + 2..].find("}}") {
                    let key = input[i + 2..i + 2 + end].trim();
                    if let Some(v) = self.map.get(key) {
                        out.push_str(v);
                        i = i + 2 + end + 2;
                        continue;
                    } else {
                        unknown.insert(key.to_string());
                    }
                }
            }
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        out
    }
}

fn is_han(ch: char) -> bool {
    matches!(ch as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF)
}

/// 单个汉字取拼音（不带声调）
fn han_pinyin(ch: char) -> Option<String> {
    let mut buf = [0u8; 4];
    let s: &str = ch.encode_utf8(&mut buf);
    s.to_pinyin()
        .next()
        .flatten()
        .map(|p| p.plain().to_string())
}

/// 切成 ASCII 单词：汉字转拼音，其余非 ASCII 字符丢弃
fn ascii_tokens(s: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut buf = String::new();
    fn flush(buf: &mut String, tokens: &mut Vec<String>) {
        if !buf.is_empty() {
            tokens.push(std::mem::take(buf));
        }
    }
    for ch in s.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            buf.push(ch.to_ascii_lowercase());
        } else if is_han(ch) {
            flush(&mut buf, &mut tokens);
            if let Some(p) = han_pinyin(ch) {
                tokens.push(p);
            }
        } else {
            flush(&mut buf, &mut tokens);
        }
    }
    flush(&mut buf, &mut tokens);
    tokens
}

/// `我的应用` / `My App` → `wo-de-ying-yong` / `my-app`
pub fn slugify(s: &str) -> String {
    ascii_tokens(s).join("-")
}

fn capitalize(token: &str) -> String {
    let mut c = token.chars();
    match c.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
        None => String::new(),
    }
}

/// `my-app` / `我的应用` → `MyApp` / `WoDeYingYong`
pub fn pascal_case(s: &str) -> String {
    ascii_tokens(s)
        .iter()
        .map(String::as_str)
        .map(capitalize)
        .collect()
}

/// 作者名规范化：`张三` → `Zhang San`，`admin` → `Admin`
pub fn title_name(s: &str) -> String {
    ascii_tokens(s)
        .iter()
        .map(String::as_str)
        .map(capitalize)
        .collect::<Vec<_>>()
        .join(" ")
}

/// 两个短字符串的编辑距离（用于占位符拼写提示）
pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_works() {
        assert_eq!(slugify("My App"), "my-app");
        assert_eq!(slugify("my_app"), "my-app");
        assert_eq!(slugify("Hello.World"), "hello-world");
    }

    #[test]
    fn chinese_to_pinyin() {
        assert_eq!(slugify("我的应用"), "wo-de-ying-yong");
        assert_eq!(pascal_case("我的应用"), "WoDeYingYong");
        assert_eq!(title_name("张三"), "Zhang San");
        assert_eq!(slugify("张三的工具"), "zhang-san-de-gong-ju");
    }

    #[test]
    fn pascal_works() {
        assert_eq!(pascal_case("my-app"), "MyApp");
        assert_eq!(pascal_case("user_service"), "UserService");
    }

    #[test]
    fn render_keeps_unknown() {
        let mut m = BTreeMap::new();
        m.insert("a".to_string(), "1".to_string());
        let v = Vars { map: m };
        let mut unknown = BTreeSet::new();
        assert_eq!(v.render("{{a}}-{{b}}", &mut unknown), "1-{{b}}");
        assert!(unknown.contains("b"));
    }
}
