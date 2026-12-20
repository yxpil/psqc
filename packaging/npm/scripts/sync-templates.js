#!/usr/bin/env node
// npm pack / publish 前把仓库根目录的 templates/ 复制进包内。
// 用户安装后可以直接改 node_modules/psqc/templates/*.toml，无需重新编译。
"use strict";

const fs = require("fs");
const path = require("path");

const src = path.resolve(__dirname, "..", "..", "..", "templates");
const dst = path.resolve(__dirname, "..", "templates");

function copyDir(from, to) {
  fs.mkdirSync(to, { recursive: true });
  for (const entry of fs.readdirSync(from, { withFileTypes: true })) {
    const a = path.join(from, entry.name);
    const b = path.join(to, entry.name);
    if (entry.isDirectory()) {
      copyDir(a, b);
    } else {
      fs.copyFileSync(a, b);
    }
  }
}

if (!fs.existsSync(src)) {
  console.error(`[psqc] 找不到模板目录：${src}`);
  process.exit(1);
}
copyDir(src, dst);
for (const name of ["psqc.toml", "dependencies.toml", "errors.toml"]) {
  const file = path.resolve(__dirname, "..", "..", "..", name);
  if (fs.existsSync(file)) {
    fs.copyFileSync(file, path.resolve(__dirname, "..", name));
  }
}
console.log(`[psqc] 模板与默认配置已同步到 ${path.resolve(__dirname, "..")}`);
