# psqc

一条命令铺好规范工程目录：**93 个内置模板**，单文件零依赖。

```bash
pip install psqc

psqc javaweb my-app      # Spring Boot 分层工程
psqc ui                  # 交互式选择器
psqc vtreact shop        # 模糊名字也认
psqc list                # 浏览全部模板
```

- 支持 Java / Spring Boot / Quarkus、React / Vue / Next / Nuxt / SvelteKit、Node / Nest / Fastify / Hono、Python / FastAPI / Flask / Django、Rust / Axum / Actix、Go / Gin / Echo、PHP / Ruby / Swift、Docker / Terraform / Kustomize 等
- 中文工程名自动转拼音：`psqc javaweb 我的应用` → 包名 `com.example.wodeyingyong`
- 从账户名、本地时间到许可证全部自动填好

当前 wheel 内置 Windows x64 二进制；其他平台请从
[GitHub Releases](https://github.com/yxpil/psqc/releases) 下载，或
`cargo install --git https://github.com/yxpil/psqc`。

MIT License · 源码：https://github.com/yxpil/psqc
