# psqc

一条命令生成规范工程目录：**154 个内置模板**，单文件零依赖。

```bash
npx psqc                       # 交互式 TUI
npx psqc java-web my-app       # 创建 Java Web 工程
npx psqc info java-web         # 查看结构、依赖、可选项
npx psqc new java-web my-app --option redis,security
```

## 平台

`postinstall` 会按当前平台从 GitHub Release 下载对应二进制并校验 SHA256：

- Windows x64 —— `psqc-x86_64-pc-windows-msvc.zip`
- macOS Intel / Apple Silicon —— `psqc-x86_64-apple-darwin.tar.gz` / `psqc-aarch64-apple-darwin.tar.gz`
- Linux x64 —— `psqc-x86_64-unknown-linux-musl.tar.gz`

其他架构请用：

```bash
cargo install --git https://github.com/yxpil/psqc
```

## 常用命令

```bash
psqc list                      # 列出模板
psqc search react              # 模糊搜索
psqc deps java-web             # 依赖与安装方式
psqc doctor                    # 本机缺什么
psqc update                    # 检查更新
```

文档与源码：https://github.com/yxpil/psqc
