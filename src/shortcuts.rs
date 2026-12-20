//! 为生成出来的工程补一套「开箱即用」的编译 / 启动快捷脚本。
//!
//! 模板里的 `notes` 已经写清楚了安装、构建、启动命令，这里把它们按阶段拆开，
//! 分别渲染成 Windows 的 `.bat` 和 macOS / Linux 的 `.sh`：
//!
//! - `build.*`：装依赖 + 构建 / 测试
//! - `run.*`：装依赖 + 启动开发服务
//! - `test.*`、`clean.*`：模板里确实有对应命令时才生成
//!
//! 脚本里的命令来自模板本身，因此不需要在 TOML 里重复维护一份；
//! 如果模板已经自带同名脚本，则保留模板的版本，不覆盖。

use std::fmt::Write as _;

use crate::runner::{Phase, Step};

/// 一套已经分好类的命令。
#[derive(Debug, Default, PartialEq, Eq)]
struct Commands {
    install: Vec<String>,
    build: Vec<String>,
    run: Vec<String>,
    test: Vec<String>,
    clean: Vec<String>,
}

/// 生成快捷脚本；`existing` 里已有的路径会被跳过。
pub fn generate(
    template_id: &str,
    notes: &[String],
    existing: &[(String, String)],
) -> Vec<(String, String)> {
    let mut cmds = collect(notes);
    infer_from_files(existing, &mut cmds);
    sort_install(&mut cmds.install);
    let mut out: Vec<(String, String)> = vec![
        (
            "build.bat".to_string(),
            batch_script(template_id, "build", &cmds, Kind::Build),
        ),
        (
            "run.bat".to_string(),
            batch_script(template_id, "run", &cmds, Kind::Run),
        ),
        (
            "build.sh".to_string(),
            shell_script(template_id, "build", &cmds, Kind::Build),
        ),
        (
            "run.sh".to_string(),
            shell_script(template_id, "run", &cmds, Kind::Run),
        ),
    ];

    if !cmds.test.is_empty() {
        out.push((
            "test.bat".to_string(),
            batch_script(template_id, "test", &cmds, Kind::Test),
        ));
        out.push((
            "test.sh".to_string(),
            shell_script(template_id, "test", &cmds, Kind::Test),
        ));
    }
    if !cmds.clean.is_empty() {
        out.push((
            "clean.bat".to_string(),
            batch_script(template_id, "clean", &cmds, Kind::Clean),
        ));
        out.push((
            "clean.sh".to_string(),
            shell_script(template_id, "clean", &cmds, Kind::Clean),
        ));
    }

    out.retain(|(path, _)| !existing.iter().any(|(p, _)| p == path));
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Build,
    Run,
    Test,
    Clean,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Os {
    Windows,
    Unix,
}

fn collect(notes: &[String]) -> Commands {
    let mut out = Commands::default();

    for note in notes {
        let Some(command) = clean_command(note) else {
            continue;
        };
        let Some(step) = Step::parse(&command) else {
            continue;
        };
        if step.phase == Phase::Navigate {
            continue;
        }

        let lower = command.to_ascii_lowercase();
        if is_verification(&lower) {
            continue;
        }
        let phase = classify(&step.phase, &lower, &command);

        match phase {
            Phase::Install => push_unique(&mut out.install, command),
            Phase::Dev => push_unique(&mut out.run, command),
            Phase::Other => {
                if looks_like_test(&lower) {
                    // 构建脚本也保留测试，`test.*` 则是单独入口。
                    push_unique(&mut out.build, command.clone());
                    push_unique(&mut out.test, command);
                } else if looks_like_clean(&lower) {
                    push_unique(&mut out.clean, command);
                } else {
                    push_unique(&mut out.build, command);
                }
            }
            Phase::Navigate => {}
        }
    }

    // 有些库模板只写了 `./target/app` 之类的启动命令，runner 会归到 Other；
    // 这里补一条启动入口，避免 run.* 完全为空。
    if out.run.is_empty() {
        for command in &out.build {
            let lower = command.to_ascii_lowercase();
            if is_runnable_binary(&lower) {
                push_unique(&mut out.run, command.clone());
            }
        }
    }

    out
}

/// 模板的 notes 不一定写全「构建」命令（例如 Node 只写了 `npm run dev`），
/// 这里再看一眼生成出来的文件，按生态补齐最常见的 build / run / test / clean。
fn infer_from_files(files: &[(String, String)], cmds: &mut Commands) {
    let get = |name: &str| {
        files
            .iter()
            .find(|(p, _)| p == name)
            .map(|(_, body)| body.as_str())
    };
    let has = |name: &str| files.iter().any(|(p, _)| p == name);
    let has_prefix = |prefix: &str| files.iter().any(|(p, _)| p.starts_with(prefix));

    // Node / 前端
    if let Some(body) = get("package.json") {
        let json: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
        let scripts = json.get("scripts").and_then(|s| s.as_object());
        let pm = if has("pnpm-lock.yaml") {
            "pnpm"
        } else if has("yarn.lock") {
            "yarn"
        } else if has("bun.lockb") || has("bun.lock") {
            "bun"
        } else if let Some(value) = json.get("packageManager").and_then(|v| v.as_str()) {
            if value.starts_with("pnpm") {
                "pnpm"
            } else if value.starts_with("yarn") {
                "yarn"
            } else if value.starts_with("bun") {
                "bun"
            } else {
                "npm"
            }
        } else {
            "npm"
        };
        push_unique(&mut cmds.install, install_for_pm(pm));
        if let Some(scripts) = scripts {
            if scripts.contains_key("build") {
                push_unique(&mut cmds.build, run_script(pm, "build"));
            }
            if scripts.contains_key("dev") {
                add_run(cmds, run_script(pm, "dev"));
            } else if scripts.contains_key("start") {
                add_run(cmds, start_script(pm));
            } else if scripts.contains_key("serve") {
                add_run(cmds, run_script(pm, "serve"));
            }
            if let Some(test) = scripts.get("test").and_then(|v| v.as_str()) {
                if !test.contains("no test specified") {
                    push_unique(&mut cmds.test, test_script(pm));
                }
            }
            if scripts.contains_key("clean") {
                push_unique(&mut cmds.clean, run_script(pm, "clean"));
            }
        }
    }

    // Rust
    if let Some(body) = get("Cargo.toml") {
        push_unique(&mut cmds.install, "cargo fetch".to_string());
        push_unique(&mut cmds.build, "cargo build".to_string());
        let has_bin = has("src/main.rs")
            || has_prefix("src/bin/")
            || body.contains("[[bin]]")
            || body.contains("[[example]]");
        if has_bin {
            add_run(cmds, "cargo run".to_string());
        }
        push_unique(&mut cmds.test, "cargo test".to_string());
        push_unique(&mut cmds.clean, "cargo clean".to_string());
    }

    // Go
    if get("go.mod").is_some() {
        push_unique(&mut cmds.install, "go mod download".to_string());
        push_unique(&mut cmds.build, "go build ./...".to_string());
        if has("main.go") {
            add_run(cmds, "go run .".to_string());
        } else if let Some((path, _)) = files
            .iter()
            .find(|(p, _)| p.starts_with("cmd/") && p.ends_with(".go"))
        {
            if let Some((dir, _)) = path.rsplit_once('/') {
                add_run(cmds, format!("go run ./{dir}"));
            }
        }
        push_unique(&mut cmds.test, "go test ./...".to_string());
        push_unique(&mut cmds.clean, "go clean".to_string());
    }

    // Java Maven / Gradle
    if let Some(body) = get("pom.xml") {
        push_unique(&mut cmds.build, "mvn package".to_string());
        if body.contains("spring-boot") {
            add_run(cmds, "mvn spring-boot:run".to_string());
        }
        push_unique(&mut cmds.test, "mvn test".to_string());
        push_unique(&mut cmds.clean, "mvn clean".to_string());
    }
    if get("build.gradle").is_some() || get("build.gradle.kts").is_some() {
        let gradle = if has("gradlew") || has("gradlew.bat") {
            "./gradlew"
        } else {
            "gradle"
        };
        push_unique(&mut cmds.build, format!("{gradle} build"));
        if get("build.gradle")
            .or_else(|| get("build.gradle.kts"))
            .is_some_and(|b| b.contains("spring-boot") || b.contains("bootRun"))
        {
            add_run(cmds, format!("{gradle} bootRun"));
        }
        push_unique(&mut cmds.test, format!("{gradle} test"));
        push_unique(&mut cmds.clean, format!("{gradle} clean"));
    }

    // Python
    let python = if has("manage.py") {
        Some("python manage.py runserver")
    } else if has("app.py") {
        Some("python app.py")
    } else if has("main.py") {
        Some("python main.py")
    } else if has("src/main.py") {
        Some("python src/main.py")
    } else {
        None
    };
    let is_python = python.is_some()
        || has("pyproject.toml")
        || has("requirements.txt")
        || has("setup.py")
        || has("Pipfile");
    if is_python {
        if has("uv.lock") {
            push_unique(&mut cmds.install, "uv sync".to_string());
        } else if has("requirements.txt") {
            push_unique(
                &mut cmds.install,
                "pip install -r requirements.txt".to_string(),
            );
        } else if has("pyproject.toml") || has("setup.py") {
            push_unique(&mut cmds.install, "pip install -e .".to_string());
        }
        let target = if has_prefix("src/") { "src" } else { "." };
        push_unique(&mut cmds.build, format!("python -m compileall -q {target}"));
        if let Some(run) = python {
            add_run(cmds, run.to_string());
        }
        if has_prefix("tests/") || has_prefix("test_") {
            push_unique(&mut cmds.test, "pytest -q".to_string());
        }
    }

    // C / C++ CMake
    if get("CMakeLists.txt").is_some() {
        if !cmds
            .build
            .iter()
            .any(|c| c.contains("cmake") && c.contains("-B") && !c.contains("--build"))
        {
            cmds.build.insert(0, "cmake -B build".to_string());
        }
        if !cmds.build.iter().any(|c| c.contains("cmake --build")) {
            push_unique(&mut cmds.build, "cmake --build build".to_string());
        }
        push_unique(
            &mut cmds.test,
            "ctest --test-dir build --output-on-failure".to_string(),
        );
        push_unique(
            &mut cmds.clean,
            "cmake -E remove_directory build".to_string(),
        );
    }

    // .NET
    let has_csproj = files.iter().any(|(p, _)| p.ends_with(".csproj"));
    let has_sln = files.iter().any(|(p, _)| p.ends_with(".sln"));
    if has_csproj || has_sln {
        push_unique(&mut cmds.install, "dotnet restore".to_string());
        push_unique(&mut cmds.build, "dotnet build".to_string());
        if files.iter().any(|(p, _)| p.ends_with("Program.cs"))
            || files.iter().any(|(_, b)| b.contains("<OutputType>Exe"))
        {
            add_run(cmds, "dotnet run".to_string());
        }
        push_unique(&mut cmds.test, "dotnet test".to_string());
        push_unique(&mut cmds.clean, "dotnet clean".to_string());
    }

    // Flutter / Dart
    if get("pubspec.yaml").is_some() {
        push_unique(&mut cmds.install, "flutter pub get".to_string());
        if has_prefix("web/") {
            push_unique(&mut cmds.build, "flutter build web".to_string());
        } else {
            push_unique(&mut cmds.build, "flutter build apk".to_string());
        }
        add_run(cmds, "flutter run".to_string());
        push_unique(&mut cmds.test, "flutter test".to_string());
        push_unique(&mut cmds.clean, "flutter clean".to_string());
    }

    // Swift
    if get("Package.swift").is_some() {
        push_unique(&mut cmds.build, "swift build".to_string());
        add_run(cmds, "swift run".to_string());
        push_unique(&mut cmds.test, "swift test".to_string());
        push_unique(&mut cmds.clean, "swift package clean".to_string());
    }

    // Zig
    if get("build.zig").is_some() {
        push_unique(&mut cmds.build, "zig build".to_string());
        add_run(cmds, "zig build run".to_string());
        push_unique(&mut cmds.test, "zig build test".to_string());
    }

    // Makefile 兜底：只在没有识别出构建系统时补，避免重复跑两套。
    if cmds.build.is_empty() {
        if let Some(body) = get("Makefile") {
            push_unique(&mut cmds.build, "make".to_string());
            if body.lines().any(|l| l.trim_start().starts_with("test:")) {
                push_unique(&mut cmds.test, "make test".to_string());
            }
            if body.lines().any(|l| l.trim_start().starts_with("run:")) {
                add_run(cmds, "make run".to_string());
            }
            if body.lines().any(|l| l.trim_start().starts_with("clean:")) {
                push_unique(&mut cmds.clean, "make clean".to_string());
            }
        }
    }
}

fn install_for_pm(pm: &str) -> String {
    match pm {
        "pnpm" => "pnpm install".to_string(),
        "yarn" => "yarn install".to_string(),
        "bun" => "bun install".to_string(),
        _ => "npm install".to_string(),
    }
}

fn run_script(pm: &str, name: &str) -> String {
    match pm {
        "yarn" => format!("yarn {name}"),
        "pnpm" => format!("pnpm {name}"),
        "bun" => format!("bun run {name}"),
        _ => format!("npm run {name}"),
    }
}

fn start_script(pm: &str) -> String {
    match pm {
        "yarn" => "yarn start".to_string(),
        "pnpm" => "pnpm start".to_string(),
        "bun" => "bun run start".to_string(),
        _ => "npm start".to_string(),
    }
}

fn test_script(pm: &str) -> String {
    match pm {
        "yarn" => "yarn test".to_string(),
        "pnpm" => "pnpm test".to_string(),
        "bun" => "bun run test".to_string(),
        _ => "npm test".to_string(),
    }
}

fn classify(phase: &Phase, lower: &str, command: &str) -> Phase {
    match phase {
        Phase::Install => Phase::Install,
        Phase::Dev => Phase::Dev,
        Phase::Navigate => Phase::Navigate,
        Phase::Other => {
            if is_setup(lower) {
                Phase::Install
            } else if is_run_like(lower, command) {
                Phase::Dev
            } else {
                Phase::Other
            }
        }
    }
}

fn is_setup(lower: &str) -> bool {
    const SETUP: &[&str] = &[
        "-m venv",
        "virtualenv",
        "activate",
        "manage.py migrate",
        "manage.py makemigrations",
        "prisma migrate",
        "db:seed",
        "database:seed",
        "alembic upgrade",
    ];
    SETUP.iter().any(|x| lower.contains(x))
}

fn is_run_like(lower: &str, command: &str) -> bool {
    // `npm run build` / `run test` 这类不是启动服务。
    const NOT_RUN: &[&str] = &[
        "run build",
        "run test",
        "run lint",
        "run check",
        "run format",
        "run typecheck",
        "run type-check",
        "run generate",
        "run codegen",
        "run migrate",
    ];
    if NOT_RUN.iter().any(|x| lower.contains(x)) {
        return false;
    }

    const RUN_HINTS: &[&str] = &[
        "make run", "just run", "task run", " run", " start", "serve", " dev", "preview", "up -d",
        "watch",
    ];
    if RUN_HINTS.iter().any(|x| lower.contains(x)) {
        return true;
    }

    // 直接跑编译产物：`./app`、`bin/server`、`target/release/app`。
    if command.starts_with("./") || command.starts_with(".\\") {
        return true;
    }

    // 常见的 Python 入口脚本；迁移 / 管理命令除外。
    if (lower.starts_with("python ") || lower.starts_with("python3 ") || lower.starts_with("py "))
        && lower.contains(".py")
        && !lower.contains("manage.py migrate")
        && !lower.contains("manage.py makemigrations")
        && !lower.contains("manage.py collectstatic")
        && !lower.contains("-m venv")
    {
        return true;
    }

    false
}

fn is_runnable_binary(lower: &str) -> bool {
    (lower.starts_with("./") || lower.starts_with(".\\"))
        && !lower.contains("build")
        && !lower.contains("test")
        && !lower.contains("clean")
        && !lower.contains("install")
}

fn looks_like_test(lower: &str) -> bool {
    ["test", "pytest", "vitest", "jest", "ctest", "check"]
        .iter()
        .any(|x| lower.contains(x))
        && !lower.contains("latest")
}

fn looks_like_clean(lower: &str) -> bool {
    lower.contains("clean") || lower.contains("distclean")
}

fn push_unique(list: &mut Vec<String>, command: String) {
    if !list.iter().any(|x| x == &command) {
        list.push(command);
    }
}

/// 启动脚本通常只能有一个常驻入口；notes 里已经有时就不再补生态默认值。
fn add_run(cmds: &mut Commands, command: String) {
    if cmds.run.is_empty() {
        push_unique(&mut cmds.run, command);
    }
}

/// 依赖安装顺序很重要：先建虚拟环境、再激活、再装包、最后跑数据库迁移。
fn sort_install(list: &mut [String]) {
    list.sort_by_key(|command| {
        let lower = command.to_ascii_lowercase();
        if lower.contains("-m venv") || lower.contains("virtualenv") {
            0
        } else if lower.contains("activate") {
            1
        } else if lower.contains("migrate") || lower.contains("makemigrations") {
            3
        } else {
            2
        }
    });
}

fn is_verification(lower: &str) -> bool {
    const CHECKERS: &[&str] = &[
        "curl ",
        "curl.exe",
        "wget ",
        "xdg-open",
        "open http",
        "start http",
        "ping ",
        "test-netconnection",
        "invoke-webrequest",
    ];
    CHECKERS.iter().any(|x| lower.starts_with(x))
}

/// 从 notes 里提取一条可执行命令，去掉编号、反引号和末尾的中文说明。
fn clean_command(note: &str) -> Option<String> {
    let mut s = note.trim().to_string();
    if s.is_empty() || s.starts_with('#') || s.starts_with("//") || s.starts_with("rem ") {
        return None;
    }

    // Markdown 列表 / 编号
    while let Some(rest) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")) {
        s = rest.trim().to_string();
    }
    let mut chars = s.char_indices();
    if let Some((_, first)) = chars.next() {
        if first.is_ascii_digit() {
            let mut idx = 0usize;
            for (i, c) in s.char_indices() {
                if c.is_ascii_digit() {
                    idx = i + c.len_utf8();
                } else {
                    break;
                }
            }
            let tail = &s[idx..];
            if let Some(rest) = tail.strip_prefix(". ").or_else(|| tail.strip_prefix(") ")) {
                s = rest.trim().to_string();
            }
        }
    }

    // 去掉整行反引号
    if s.starts_with('`') && s.ends_with('`') && s.len() >= 2 {
        s = s.trim_matches('`').trim().to_string();
    }

    // 去掉命令末尾的「（Windows）」「(可选)」说明
    s = strip_trailing_note(&s);

    // 去掉行尾注释，避免 batch 把 `# xxx` 当参数
    for marker in [" #", "\t#", " //"] {
        if let Some(pos) = s.find(marker) {
            s.truncate(pos);
        }
    }
    s = s.trim().to_string();

    if s.is_empty() || s.contains("{{") || s.contains("}}") {
        return None;
    }
    // `<Qt6 安装路径>` 这类明显是要用户替换的占位符，不能直接塞进脚本。
    if s.contains('<') && s.contains('>') {
        return None;
    }
    // 纯说明文字不生成脚本命令
    if s.starts_with("打开") || s.starts_with("访问") || s.starts_with("浏览器") {
        return None;
    }
    Some(s)
}

fn strip_trailing_note(s: &str) -> String {
    let trimmed = s.trim_end();
    if let Some(pos) = trimmed.rfind('（') {
        if trimmed.ends_with('）') && pos > 0 {
            return trimmed[..pos].trim().to_string();
        }
    }
    if trimmed.ends_with(')') {
        if let Some(pos) = trimmed.rfind(" (") {
            let inside = &trimmed[pos + 2..trimmed.len() - 1];
            let inside_lower = inside.to_ascii_lowercase();
            if inside_lower.starts_with("windows")
                || inside_lower.starts_with("linux")
                || inside_lower.starts_with("mac")
                || inside_lower.starts_with("unix")
                || !inside.is_ascii()
            {
                return trimmed[..pos].trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

fn commands_for(cmds: &Commands, kind: Kind) -> Vec<&str> {
    let mut out = Vec::new();
    match kind {
        Kind::Build => {
            out.extend(cmds.install.iter().map(String::as_str));
            out.extend(cmds.build.iter().map(String::as_str));
        }
        Kind::Run => {
            out.extend(cmds.install.iter().map(String::as_str));
            out.extend(cmds.run.iter().map(String::as_str));
        }
        Kind::Test => {
            out.extend(cmds.install.iter().map(String::as_str));
            out.extend(cmds.test.iter().map(String::as_str));
        }
        Kind::Clean => out.extend(cmds.clean.iter().map(String::as_str)),
    }
    out
}

fn batch_script(template_id: &str, action: &str, cmds: &Commands, kind: Kind) -> String {
    let mut out = String::new();
    let mut line = |text: String| {
        out.push_str(&text);
        out.push_str("\r\n");
    };
    line("@echo off".to_string());
    line("chcp 65001 >nul".to_string());
    line("setlocal".to_string());
    line("cd /d \"%~dp0\"".to_string());
    line(format!(
        "rem Generated by psqc {} - template: {}",
        env!("CARGO_PKG_VERSION"),
        template_id
    ));
    line(format!(
        "rem Windows {} shortcut. Feel free to edit.",
        action
    ));
    line(String::new());
    line(format!("echo [psqc] {} ...", action));

    let list = commands_for(cmds, kind);
    if list.is_empty() {
        line(format!(
            "echo [psqc] No {} command is recorded for this template.",
            action
        ));
        line("echo [psqc] Add your command below, or edit the template notes.".to_string());
        line("exit /b 0".to_string());
        return out;
    }

    for command in list {
        let adapted = adapt(command, Os::Windows);
        for part in split_chain(&adapted) {
            let text = if part.to_ascii_lowercase().starts_with("call ") {
                part
            } else {
                format!("call {part}")
            };
            line(text);
            line("if errorlevel 1 goto :fail".to_string());
        }
    }

    line("echo.".to_string());
    line(format!("echo [psqc] {} done.", action));
    line("exit /b 0".to_string());
    line(":fail".to_string());
    line("echo.".to_string());
    line(format!(
        "echo [psqc] {} failed. See the message above.",
        action
    ));
    line("exit /b 1".to_string());
    out
}

fn shell_script(template_id: &str, action: &str, cmds: &Commands, kind: Kind) -> String {
    let mut out = String::new();
    out.push_str("#!/usr/bin/env sh\n");
    out.push_str("set -e\n");
    out.push_str("cd \"$(dirname \"$0\")\"\n");
    let _ = writeln!(
        out,
        "# Generated by psqc {} - template: {}",
        env!("CARGO_PKG_VERSION"),
        template_id
    );
    let _ = writeln!(
        out,
        "# macOS / Linux {} shortcut. Feel free to edit.\n",
        action
    );
    let _ = writeln!(out, "printf '%s\\n' '[psqc] {} ...'", action);

    let list = commands_for(cmds, kind);
    if list.is_empty() {
        let _ = writeln!(
            out,
            "printf '%s\\n' '[psqc] No {} command is recorded for this template.'",
            action
        );
        let _ = writeln!(
            out,
            "printf '%s\\n' '[psqc] Add your command below, or edit the template notes.'"
        );
        out.push_str("exit 0\n");
        return out;
    }

    for command in list {
        let adapted = adapt(command, Os::Unix);
        for part in split_chain(&adapted) {
            let _ = writeln!(out, "{part}");
        }
    }

    out.push('\n');
    let _ = writeln!(out, "printf '%s\\n' '[psqc] {} done.'", action);
    out
}

/// 按 `&&` 拆成多行，方便 batch 逐条 `call` 并检查 errorlevel。
fn split_chain(command: &str) -> Vec<String> {
    command
        .split("&&")
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn adapt(command: &str, os: Os) -> String {
    let mut c = command.trim().to_string();
    const ACT: &str = "__PSQC_ACTIVATE__";

    // 虚拟环境激活脚本：先把各种写法统一成占位符，再一次性换成目标平台写法，
    // 避免 `.bat` 被二次替换成 `.bat.bat`。
    c = c.replace(". .venv/bin/activate", ACT);
    c = c.replace(". .venv\\Scripts\\activate.bat", ACT);
    c = c.replace(". .venv\\Scripts\\activate", ACT);
    c = c.replace(".venv/Scripts/activate.bat", ACT);
    c = c.replace(".venv/Scripts/activate", ACT);
    c = c.replace(".venv\\Scripts\\activate.bat", ACT);
    c = c.replace(".venv\\Scripts\\activate", ACT);
    c = c.replace(".venv/bin/activate", ACT);
    c = c.replace(". .venv", ACT);

    match os {
        Os::Windows => {
            c = c.replace("./gradlew", "gradlew.bat");
            c = c.replace(".\\gradlew", "gradlew.bat");
            c = c.replace("./mvnw", "mvnw.cmd");
            c = c.replace("./", ".\\");
            c = c.replace(ACT, "call .venv\\Scripts\\activate.bat");
        }
        Os::Unix => {
            c = c.replace("gradlew.bat", "./gradlew");
            c = c.replace("mvnw.cmd", "./mvnw");
            c = c.replace(ACT, ". .venv/bin/activate");
            // Unix 上通常没有 `python`，但一定有 python3
            if c.starts_with("python ") {
                c = format!("python3 {}", &c["python ".len()..]);
            }
        }
    }

    c.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn splits_notes_into_build_and_run() {
        let cmds = collect(&notes(&[
            "cd demo",
            "npm install",
            "npm run build",
            "npm run dev",
            "打开 http://localhost:5173",
        ]));
        assert_eq!(cmds.install, vec!["npm install"]);
        assert_eq!(cmds.build, vec!["npm run build"]);
        assert_eq!(cmds.run, vec!["npm run dev"]);
        assert!(cmds.test.is_empty());
    }

    #[test]
    fn generates_both_platforms() {
        let files = generate("node-vite", &notes(&["npm install", "npm run dev"]), &[]);
        let names: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(names, vec!["build.bat", "run.bat", "build.sh", "run.sh"]);
        let batch = &files[1].1;
        assert!(batch.contains("cd /d \"%~dp0\""));
        assert!(batch.contains("call npm install"));
        assert!(batch.contains("call npm run dev"));
        let shell = &files[3].1;
        assert!(shell.starts_with("#!/usr/bin/env sh"));
        assert!(shell.contains("npm run dev"));
    }

    #[test]
    fn keeps_template_script_on_collision() {
        let existing = vec![("build.bat".to_string(), "custom".to_string())];
        let files = generate("x", &notes(&["cargo build"]), &existing);
        assert!(!files.iter().any(|(p, _)| p == "build.bat"));
        assert!(files.iter().any(|(p, _)| p == "build.sh"));
    }

    #[test]
    fn python_venv_is_adapted_for_both_platforms() {
        let files = generate(
            "py",
            &notes(&[
                "python -m venv .venv",
                "pip install -r requirements.txt",
                "python app.py",
            ]),
            &[],
        );
        let batch = &files[0].1;
        assert!(batch.contains("call python -m venv .venv"));
        let shell = &files[2].1;
        assert!(shell.contains("python3 -m venv .venv"));
    }

    #[test]
    fn make_run_becomes_run_shortcut() {
        let cmds = collect(&notes(&["make", "make run"]));
        assert_eq!(cmds.build, vec!["make"]);
        assert_eq!(cmds.run, vec!["make run"]);
    }

    #[test]
    fn test_and_clean_get_own_scripts() {
        let cmds = collect(&notes(&["cargo test", "cargo clean"]));
        assert_eq!(cmds.test, vec!["cargo test"]);
        assert_eq!(cmds.clean, vec!["cargo clean"]);
        let files = generate("rust", &notes(&["cargo test", "cargo clean"]), &[]);
        assert!(files.iter().any(|(p, _)| p == "test.bat"));
        assert!(files.iter().any(|(p, _)| p == "clean.sh"));
    }

    #[test]
    fn infers_node_scripts_from_package_json() {
        let pkg = r#"{"scripts":{"dev":"vite","build":"vite build","test":"vitest run"}}"#;
        let files = vec![("package.json".to_string(), pkg.to_string())];
        let out = generate("vite", &notes(&["npm install"]), &files);
        let build = &out[0].1;
        assert!(build.contains("call npm install"));
        assert!(build.contains("call npm run build"));
        let run = &out[1].1;
        assert!(run.contains("call npm run dev"));
        assert!(out.iter().any(|(p, _)| p == "test.bat"));
    }

    #[test]
    fn does_not_duplicate_virtualenv_activation() {
        let files = generate(
            "py",
            &notes(&[
                "python -m venv .venv && .venv/Scripts/activate",
                "pip install -r requirements.txt",
            ]),
            &[],
        );
        let batch = &files[0].1;
        assert!(batch.contains("call .venv\\Scripts\\activate.bat"));
        assert!(!batch.contains(".bat.bat"));
    }

    #[test]
    fn skips_placeholder_and_health_check() {
        let cmds = collect(&notes(&[
            "cmake -S . -B build -DCMAKE_PREFIX_PATH=<Qt6 安装路径>",
            "curl http://localhost:8080/health",
            "cmake --build build",
        ]));
        assert_eq!(cmds.build, vec!["cmake --build build"]);
    }

    #[test]
    fn cmake_configure_comes_before_build() {
        let files = vec![("CMakeLists.txt".to_string(), "project(x)".to_string())];
        let out = generate("cpp", &notes(&["cmake --build build"]), &files);
        let build = &out[0].1;
        let c = build.find("cmake -B build").unwrap();
        let b = build.find("cmake --build build").unwrap();
        assert!(c < b);
    }

    #[test]
    fn only_one_run_command_is_inferred() {
        let go = vec![
            ("go.mod".to_string(), "module x".to_string()),
            ("cmd/api/main.go".to_string(), "package main".to_string()),
        ];
        let out = generate("go", &notes(&["make run", "go mod tidy"]), &go);
        let run = &out[1].1;
        assert!(run.contains("make run"));
        assert!(!run.contains("go run ./cmd/api"));
    }
}
