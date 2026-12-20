## psqc v2.8.1

修复 Wasm / SaaS 模板的实际编译问题，并补齐前端类型声明。

### 修复

- **wasm-edge 编译失败**：`worker` 升级到 `0.9`，解决 `worker-macros 0.4.2` 在 `syn` 特性解析上的报错（`syn::ItemFn` 不存在）。
- **saas-dashboard 构建失败**：补上 `src/vite-env.d.ts`，`import.meta.env` 不再报 `TS2339`。
- **可选项告警**：CORS / KV / Redis / Stripe 生成代码加上 `dead_code` 允许，单独启用某个可选项时不再出现警告。

### 验证

- `wasm-edge --all-options`：`cargo check --target wasm32-unknown-unknown` 通过。
- `wasm-app --all-options`：`cargo check` 通过。
- `saas-api --all-options`：`cargo check` 通过，无警告。
- `saas-dashboard --all-options`：`npm install && npm run build` 通过。
- 项目自身：44 项测试通过，`cargo clippy --all-targets -- -D warnings` 通过。

### 安装

- Windows：下载 `psqc-x86_64-pc-windows-msvc.zip`
- macOS Apple Silicon：`psqc-aarch64-apple-darwin.tar.gz`
- macOS Intel：`psqc-x86_64-apple-darwin.tar.gz`
- Linux x86_64：`psqc-x86_64-unknown-linux-musl.tar.gz`

模板总数 **154**，依赖目录 **130**。
