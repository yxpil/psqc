# psqc v2.11.0

## 模板内容也支持多语言了

之前 `psqc lang en` 只翻译界面，模板列表和预览仍然是模板作者写的中文。v2.11.0 让模板 TOML 自己带翻译：

```toml
[[template]]
id = "java-web"
name = "Java Web（Spring Boot 3 + Maven，分层架构）"
description = "……"

[template.i18n.en]
name = "Java Web (Spring Boot 3 + Maven, layered)"
description = "Standard Spring Boot 3 + MyBatis + Maven layout……"
notes = ["cd {{project_name}}", "mvn spring-boot:run"]
```

可选项同样支持：

```toml
[[template.options]]
id = "redis"
name = "Redis 缓存"

[template.options.i18n.en]
name = "Redis cache"
description = "Spring Data Redis + StringRedisTemplate configuration"
```

### 规则

- 语言查找：精确匹配 → 语言前缀（`en-US` → `en`）→ 英文 → 模板原文。
- 中文界面优先显示模板原文，不会因为只有英文翻译而把中文模板变成英文。
- `Ctrl+L` / `psqc lang` 切换后立即生效，不用重启。
- TUI 列表、右侧预览、可选项、`list` / `search` / `info`、JSON 输出、创建摘要和 `{{description}}` 都使用当前语言。
- 搜索会索引所有语言的名称和描述，中文界面也能用英文关键词搜到模板。
- 文件夹模板可在 `.psqc.toml` 写 `[i18n.en]`，`psqc pack` 会原样写进生成的模板。

### 内置模板

- 154 个内置模板全部补齐英文名称与描述。
- 常用模板（Java Web、React/Vue/Next、Node、Flask/FastAPI/Django 等）同时补齐英文后续提示。
- 未翻译的 `notes` 会保留原文，命令仍可正常执行。

## 验证

- `cargo test`：48 项通过
- `cargo clippy --all-targets -- -D warnings`：通过
- 154 个 `templates/*.toml` 全部通过 TOML 解析，且均含 `[template.i18n.en]`
- Windows release 构建通过
- 便携包解压到独立目录后验证：`psqc 2.11.0`，英文界面下 `ada-cli` 等冷门模板名称/描述正常显示

## 安装

- Windows 便携包：解压后直接运行 `psqc.exe`
- 安装包：运行 NSIS / Inno Setup 安装器
- macOS / Linux：使用对应平台的 `tar.gz`
