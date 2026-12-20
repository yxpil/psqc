//! 目录树渲染（模板预览 / 生成结果展示）

use std::collections::BTreeMap;

#[derive(Debug, Default, Clone)]
pub struct Node {
    children: BTreeMap<String, Node>,
    file: bool,
}

impl Node {
    pub fn is_dir(&self) -> bool {
        !self.file
    }
}

/// 从相对路径列表构建树
pub fn build(paths: &[String]) -> Node {
    let mut root = Node::default();
    for p in paths {
        let mut cur = &mut root;
        let parts: Vec<&str> = p
            .split(['/', '\\'])
            .filter(|s| !s.is_empty() && *s != ".")
            .collect();
        if parts.is_empty() {
            continue;
        }
        let n = parts.len();
        for (i, part) in parts.iter().enumerate() {
            cur = cur.children.entry(part.to_string()).or_default();
            cur.file = i == n - 1;
        }
    }
    root
}

/// 渲染成 `├──` 风格的行
pub fn render(root_label: &str, node: &Node, max_lines: usize) -> Vec<String> {
    let mut lines = vec![format!("{root_label}/")];
    render_children(node, "", &mut lines, max_lines);
    if lines.len() >= max_lines {
        lines.truncate(max_lines);
        lines.push("…".to_string());
    }
    lines
}

fn render_children(node: &Node, prefix: &str, lines: &mut Vec<String>, max_lines: usize) {
    if lines.len() >= max_lines {
        return;
    }
    let mut items: Vec<(&String, &Node)> = node.children.iter().collect();
    // 目录优先，然后按名字
    items.sort_by(|a, b| {
        let (ka, kb) = (a.1.is_dir(), b.1.is_dir());
        kb.cmp(&ka).then_with(|| a.0.cmp(b.0))
    });
    let n = items.len();
    for (i, (name, child)) in items.iter().enumerate() {
        if lines.len() >= max_lines {
            return;
        }
        let last = i + 1 == n;
        let branch = if last { "└── " } else { "├── " };
        let suffix = if child.is_dir() { "/" } else { "" };
        lines.push(format!("{prefix}{branch}{name}{suffix}"));
        if child.is_dir() {
            let next = format!("{prefix}{}", if last { "    " } else { "│   " });
            render_children(child, &next, lines, max_lines);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_nested() {
        let paths = vec![
            "src/main.rs".to_string(),
            "src/lib/util.rs".to_string(),
            "Cargo.toml".to_string(),
        ];
        let node = build(&paths);
        let lines = render("demo", &node, 50);
        assert_eq!(lines[0], "demo/");
        assert!(lines.contains(&"├── src/".to_string()));
        assert!(lines.contains(&"└── Cargo.toml".to_string()));
    }
}
