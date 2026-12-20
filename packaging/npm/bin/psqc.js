#!/usr/bin/env node
// psqc 的 npm 启动器：把参数透传给随包下载的原生二进制，并原样返回退出码。
"use strict";

const fs = require("fs");
const path = require("path");
const { spawnSync } = require("child_process");

const exe = path.join(__dirname, "..", "vendor", process.platform === "win32" ? "psqc.exe" : "psqc");

if (!fs.existsSync(exe)) {
  console.error(
    [
      "psqc 二进制缺失（可能是安装时跳过了下载）。",
      "重新安装：npm rebuild psqc",
      "或手动安装：cargo install --git https://github.com/yxpil/psqc",
    ].join("\n")
  );
  process.exit(127);
}

const result = spawnSync(exe, process.argv.slice(2), { stdio: "inherit" });

if (result.error) {
  console.error(`启动 psqc 失败：${result.error.message}`);
  process.exit(127);
}

process.exit(result.status === null ? 1 : result.status);
