//! 数据模型：配置文件 / 模板 / 运行时默认值

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// 一份完整配置：全局设置 + 模板列表
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Config {
    #[serde(default)]
    pub settings: Settings,
    #[serde(default, rename = "template")]
    pub templates: Vec<Template>,
}

/// 全局设置。字段全部为 Option，便于「用户配置按需覆盖内置默认值」。
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Settings {
    /// 作者（写入 pom.xml / package.json / pyproject 等）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// 许可证标识，如 MIT / Apache-2.0
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// 基础包名 / groupId，如 com.example
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// 初始版本号
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// 创建后自动 git init
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_init: Option<bool>,
    /// 用 .gitkeep 占位空目录
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gitkeep: Option<bool>,
    /// 默认输出目录
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
    /// 界面语言：zh / en / ja / ko / es / pt / fr / de / ru / it
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

impl Settings {
    /// 用 other 中已显式设置的字段覆盖 self
    pub fn merge_from(&mut self, other: &Settings) {
        macro_rules! take {
            ($($f:ident),* $(,)?) => {$(
                if other.$f.is_some() { self.$f = other.$f.clone(); }
            )*};
        }
        take!(author, email, license, group, version, git_init, gitkeep, output_dir, language);
    }
}

/// 一个工程模板
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Template {
    /// 唯一标识，也是 `psqc <id>` 的输入
    pub id: String,
    /// 展示名称
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 别名，如 javaweb / spring
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// 语言，如 Java / TypeScript
    #[serde(default)]
    pub language: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// 未指定工程名时使用的默认名
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_name: Option<String>,
    /// 需要的外部工具，如 ["java", "mvn"]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// 创建完成后的提示命令
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// 需要创建的空目录
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dirs: Vec<String>,
    /// 可选扩展：生成时按需勾选（追加依赖、文件、配置）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<TemplateOption>,
    /// 文件内容：相对路径 -> 正文（支持 {{变量}}）
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, String>,
    /// 二进制文件：相对路径 -> base64（由 `psqc pack --binary` 生成）
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub binary_files: BTreeMap<String, String>,
    /// 模板文案的多语言覆盖：语言代码 -> 名称 / 描述 / 提示
    ///
    /// ```toml
    /// [template.i18n.en]
    /// name = "Spring Boot Web"
    /// description = "..."
    /// notes = ["mvn spring-boot:run"]
    /// ```
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub i18n: BTreeMap<String, LocalizedText>,
}

/// 模板 / 可选项的本地化文案；缺省字段回退到模板自身的默认文案
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LocalizedText {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl LocalizedText {
    pub fn is_empty(&self) -> bool {
        self.name
            .as_deref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
            && self.description.trim().is_empty()
            && self.notes.is_empty()
    }
}

/// 按当前界面语言在 `i18n` 表里找文案；支持 `en` / `en-US` / `en_US` 互相匹配
pub(crate) fn localized_entry<'a>(
    map: &'a BTreeMap<String, LocalizedText>,
    lang: &str,
) -> Option<&'a LocalizedText> {
    let key = lang.trim().to_ascii_lowercase().replace('_', "-");
    if key.is_empty() {
        return None;
    }
    if let Some(v) = map.get(&key) {
        return Some(v);
    }
    let base = key.split('-').next().unwrap_or("");
    if let Some(v) = map.get(base) {
        return Some(v);
    }
    if let Some((_, v)) = map.iter().find(|(k, _)| {
        let k = k.trim().to_ascii_lowercase().replace('_', "-");
        k.split('-').next() == Some(base)
    }) {
        return Some(v);
    }
    // 模板原文通常是中文：中文界面优先显示原文，其他语言才回退英文
    if base != "en" && base != "zh" {
        if let Some(v) = map.get("en") {
            return Some(v);
        }
    }
    None
}

impl Template {
    pub fn display_name(&self) -> &str {
        localized_entry(&self.i18n, crate::i18n::current().code())
            .and_then(|l| l.name.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or(self.name.as_deref())
            .unwrap_or(&self.id)
    }

    /// 当前界面语言下的描述；没有对应翻译时回退模板默认描述
    pub fn localized_description(&self) -> &str {
        localized_entry(&self.i18n, crate::i18n::current().code())
            .map(|l| l.description.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.description)
    }

    /// 当前界面语言下的后续提示；没有对应翻译时回退模板默认提示
    pub fn localized_notes(&self) -> &[String] {
        localized_entry(&self.i18n, crate::i18n::current().code())
            .map(|l| l.notes.as_slice())
            .filter(|n| !n.is_empty())
            .unwrap_or(&self.notes)
    }

    pub fn option(&self, id: &str) -> Option<&TemplateOption> {
        self.options.iter().find(|o| o.id.eq_ignore_ascii_case(id))
    }
}

/// 模板可选项：勾选后追加依赖 / 文件 / 片段 / 提示。
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct TemplateOption {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// 没有显式选择时是否默认启用
    #[serde(default)]
    pub default: bool,
    /// 额外需要的外部工具（会参与 doctor / 创建提示）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// 勾选后追加的提示命令
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dirs: Vec<String>,
    /// 额外文件：相对路径 -> 正文
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, String>,
    /// 往已有文件里插入片段：路径 -> { marker, content }
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub append: BTreeMap<String, AppendPatch>,
    /// 可选项文案的多语言覆盖
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub i18n: BTreeMap<String, LocalizedText>,
}

impl TemplateOption {
    pub fn display_name(&self) -> &str {
        localized_entry(&self.i18n, crate::i18n::current().code())
            .and_then(|l| l.name.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or(if self.name.is_empty() {
                None
            } else {
                Some(self.name.as_str())
            })
            .unwrap_or(&self.id)
    }

    pub fn localized_description(&self) -> &str {
        localized_entry(&self.i18n, crate::i18n::current().code())
            .map(|l| l.description.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.description)
    }

    pub fn localized_notes(&self) -> &[String] {
        localized_entry(&self.i18n, crate::i18n::current().code())
            .map(|l| l.notes.as_slice())
            .filter(|n| !n.is_empty())
            .unwrap_or(&self.notes)
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct AppendPatch {
    /// 插入锚点；为空则追加到文件末尾
    #[serde(default)]
    pub marker: String,
    pub content: String,
}

/// 由 Settings 解析出的、可直接使用的具体值
#[derive(Debug, Clone)]
pub struct Defaults {
    pub author: String,
    pub email: String,
    pub license: String,
    pub group: String,
    pub version: String,
    pub git_init: bool,
    pub gitkeep: bool,
    pub output_dir: PathBuf,
}

impl Defaults {
    pub fn from(s: &Settings) -> Self {
        // 作者留空或写 auto 时，自动取当前系统账户名（去掉 域\ 前缀）
        let raw = s
            .author
            .clone()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("auto"))
            .or_else(|| std::env::var("USERNAME").ok())
            .or_else(|| std::env::var("USER").ok())
            .unwrap_or_default();
        let author = raw
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let author = if author.is_empty() {
            "author".to_string()
        } else {
            author
        };

        Self {
            author,
            email: s.email.clone().unwrap_or_default(),
            license: s.license.clone().unwrap_or_else(|| "MIT".into()),
            group: s.group.clone().unwrap_or_else(|| "com.example".into()),
            version: s.version.clone().unwrap_or_else(|| "0.1.0".into()),
            git_init: s.git_init.unwrap_or(false),
            gitkeep: s.gitkeep.unwrap_or(true),
            output_dir: PathBuf::from(s.output_dir.clone().unwrap_or_else(|| ".".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_language_fallback() {
        let mut map = BTreeMap::new();
        map.insert(
            "en".to_string(),
            LocalizedText {
                name: Some("English name".into()),
                description: "English desc".into(),
                notes: vec!["npm run dev".into()],
            },
        );
        assert_eq!(
            localized_entry(&map, "en-US").unwrap().name.as_deref(),
            Some("English name")
        );
        assert_eq!(
            localized_entry(&map, "EN_us").unwrap().description,
            "English desc"
        );
        // 没翻译的语言回退英文，再回退模板原字段
        assert_eq!(
            localized_entry(&map, "ja").unwrap().name.as_deref(),
            Some("English name")
        );
        assert!(localized_entry(&BTreeMap::new(), "en").is_none());
    }

    #[test]
    fn parses_template_and_option_i18n() {
        let cfg: Config = toml::from_str(
            r#"
[[template]]
id = "java-web"
name = "Java Web"
description = "中文描述"

[template.i18n.en]
name = "Java Web"
description = "English description"
notes = ["mvn spring-boot:run"]

[template.i18n.ja]
name = "Java Web（日本語）"

[[template.options]]
id = "redis"
name = "Redis 缓存"

[template.options.i18n.en]
name = "Redis cache"
description = "Enable Redis"
"#,
        )
        .unwrap();
        let t = &cfg.templates[0];
        assert_eq!(t.i18n["en"].name.as_deref(), Some("Java Web"));
        assert_eq!(t.i18n["en"].notes, vec!["mvn spring-boot:run"]);
        assert_eq!(t.options[0].i18n["en"].name.as_deref(), Some("Redis cache"));
        assert_eq!(t.options[0].i18n["en"].description, "Enable Redis");
    }
}
