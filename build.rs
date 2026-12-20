//! 构建脚本：扫描 templates/ 下所有 .toml，生成内置模板的 include_str! 列表。
//!
//! 好处是加模板不用改 Rust 代码——往 templates/ 里放一个 .toml 文件重新编译即可。

use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let root = PathBuf::from("templates");
    println!("cargo:rerun-if-changed=templates");

    let mut files = Vec::new();
    collect(&root, &mut files);
    files.sort();

    let mut out = String::from(
        "// 由 build.rs 生成，请勿手改\npub const BUILTIN_FILES: &[(&str, &str)] = &[\n",
    );
    for p in &files {
        println!("cargo:rerun-if-changed={}", p.display());
        let rel = p.to_string_lossy().replace('\\', "/");
        let label = rel
            .trim_start_matches("templates/")
            .trim_end_matches(".toml")
            .to_string();
        out.push_str(&format!(
            "    ({label:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/{rel}\"))),\n"
        ));
    }
    out.push_str("];\n");

    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR 未设置");
    fs::write(Path::new(&out_dir).join("builtin_templates.rs"), out)
        .expect("写入 builtin_templates.rs 失败");
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().map(|e| e == "toml").unwrap_or(false) {
            out.push(path);
        }
    }
}
