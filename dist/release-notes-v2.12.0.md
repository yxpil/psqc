# psqc v2.12.0

为**所有 154 个模板**生成跨平台「编译 / 启动」快捷脚本，生成完工程就能直接双击或命令行跑，不用先开 IDE。

## 每个工程自动带

| 文件 | 作用 |
| --- | --- |
| `build.bat` / `build.sh` | 装依赖 + 编译（Rust / Go / Java / C++ / Python 等按生态生成对应命令） |
| `run.bat` / `run.sh` | 装依赖 + 启动开发服务或可执行程序 |
| `test.bat` / `test.sh` | 模板有测试命令时生成 |
| `clean.bat` / `clean.sh` | 模板有清理命令时生成 |

## 关键行为

- **Windows 与 macOS / Linux 分开写**：`.bat` 用 `cd /d "%~dp0"`、`call`、`if errorlevel 1`；`.sh` 用 `set -e`、`cd "$(dirname "$0")"`，Unix 上自动加可执行位。
- **命令来源两层**：先读模板 `notes` 的安装 / 构建 / 启动命令，再按生成出来的文件补生态默认值，例如 `package.json` 的 `scripts.build/dev`、`Cargo.toml`、`go.mod`、`pom.xml`、`CMakeLists.txt`、`pyproject.toml`、`pubspec.yaml`。
- **自动跳过不能直接跑的内容**：`cd xxx`、`curl` / `wget` 健康检查、中文说明、`<Qt6 安装路径>` 这类占位符。
- **按平台改写**：虚拟环境激活在 Windows 用 `.venv\Scripts\activate.bat`，Unix 用 `. .venv/bin/activate`；Gradle / Maven wrapper 自动切 `gradlew.bat` / `./gradlew`。
- **不覆盖模板自带脚本**：模板里已经有同名 `build.bat` / `run.sh` 时保留模板版本。
- 生成的脚本就是普通文件，用户可以随手改；`psqc sync` 也会把快捷脚本补到旧工程里。

## 使用

```powershell
psqc vite-react shop
cd shop
.\build.bat
.\run.bat
```

```bash
psqc vite-react shop
cd shop
./build.sh
./run.sh
```

## 验证

- `cargo test`：59 项通过。
- `cargo clippy --all-targets -- -D warnings`：通过。
- 154 个模板全部生成成功，全部包含 `build.bat` / `run.bat` / `build.sh` / `run.sh`。
- 全部 `.sh` 通过 `sh -n` 语法检查。
- 实测执行生成的 `build.bat`：Vite React（npm install + tsc + vite build）、Rust CLI（cargo fetch + build + test + clippy）、Flask（venv + pip install + compileall）均成功。
