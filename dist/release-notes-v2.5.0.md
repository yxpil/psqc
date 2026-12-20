# psqc v2.5.0 — 10 种界面语言

## 新增

- **10 种界面语言**：中文、English、日本語、한국어、Español、Português、Français、Deutsch、Русский、Italiano。
- **`psqc lang` 命令**
  - `psqc lang` 查看当前语言与全部可用语言；
  - `psqc lang en` 切换并写回配置文件；
  - `psqc lang ja --temp` 只本次生效；
  - `--json` 供脚本读取。
- **全局 `--lang <CODE>`**：优先级最高，可临时覆盖配置，例如 `psqc --lang de list`。
- **TUI 内 `Ctrl+L`**：在 10 种语言间循环，界面立即重绘并持久化；底栏新增语言提示。
- **自动识别系统语言**：配置默认 `language = "auto"`，Windows 读 `GetUserDefaultUILanguage()`，macOS / Linux 读 `LC_ALL` / `LANG`，识别不到回退英文；支持 `PSQC_LANG` 环境变量。
- **覆盖范围**：TUI 全部页面与状态提示、`list` / `search` / `info` 标签、创建摘要、下一步提示、帮助页模板清单、`lang` 命令。
- **配置写回保留原样**：使用 `toml_edit` 只改 `[settings] language`，注释、自定义模板、其它字段都不动；`--config` 指定的文件写回原位置。

## 使用

```bash
psqc lang                # 查看
psqc lang en             # 切换英文并保存
psqc --lang ja info react
psqc ui                  # 界面里按 Ctrl+L 循环切换
```

配置示例：

```toml
[settings]
language = "auto"   # auto / zh / en / ja / ko / es / pt / fr / de / ru / it
```

## 验证

- `cargo test --release`：39 项全部通过（新增语言解析、翻译表完整性、配置写回保留注释、TUI 中/英/日渲染测试）。
- `cargo clippy --release -- -D warnings`：无告警。
- 10 种语言下 `search` / `list` / `info` 冒烟通过。

## 升级

```bash
psqc update --download
```

或从本页下方下载对应平台压缩包，覆盖旧 exe 即可（配置与模板会保留）。
