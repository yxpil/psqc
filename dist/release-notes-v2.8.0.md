# psqc v2.8.0

## 模板可选项（template.options）

- 模板 TOML 新增 `[[template.options]]`：`id` / `name` / `description` / `default` / `requires` / `notes` / `dirs` / `files` / `append`。
- `append` 支持按 `marker` 往已有文件插入片段，找不到 marker 时追加到末尾；可选项文件与基础文件重名会直接报错。
- 新增 CLI：`--option <ID>` / `--opt <ID>`（可重复、逗号分隔）、`--all-options`。
- TUI 新增可选项阶段：选中模板后 `↑↓` 移动、`Space` 勾选、`Enter` 下一步、`Esc` 返回。
- `psqc info <模板>` 展示可选项、默认值、额外依赖与提示；`--json` 增加 `options` 数组。
- `--wizard` 支持按编号勾选可选项，空回车使用默认项。

## Java Web 可选依赖

`java-web` 新增 7 个可选项：

- `redis`：Spring Data Redis + `RedisConfig`
- `security`：Spring Security 无状态过滤器链
- `actuator`：health / info / metrics
- `openapi`：springdoc Swagger UI
- `lombok`
- `flyway`：初始迁移 SQL
- `docker`：多阶段 Dockerfile + MySQL/Redis Compose

```bash
psqc new java-web shop --option redis,security,openapi
psqc new java-web shop --all-options
```

## 新增模板（154 个）

- `wasm-app`：Rust/WASM 应用（wasm-bindgen + Vite），可选 PWA / Docker。
- `wasm-edge`：Cloudflare Workers Rust 边缘函数，可选 CORS / KV / Cron。
- `saas-api`：Axum + SQLx + PostgreSQL 多租户 SaaS API，可选 Redis / Stripe / Docker。
- `saas-dashboard`：React + Vite + TypeScript SaaS 控制台，可选 Stripe / i18n / Docker。

## 依赖目录

`dependencies.toml` 从 126 项增至 130 项，新增：

- `wasm-pack`
- `wrangler`
- `sqlx-cli`
- `psql`（PostgreSQL Client）

## 质量

- 44 项测试通过。
- `cargo clippy --all-targets -- -D warnings` 通过。
- 四平台 Release 资产：Windows x64、macOS x64、macOS arm64、Linux x64 musl。

## 升级

```bash
psqc update --force
```

或从 Release 下载对应平台压缩包。
