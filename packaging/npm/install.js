#!/usr/bin/env node
// 安装后从 GitHub Release 拉取对应平台的 psqc 可执行文件，并校验 SHA256。
"use strict";

const fs = require("fs");
const path = require("path");
const https = require("https");
const crypto = require("crypto");

const pkg = require("./package.json");
const SHAS = {
  "2.0.0": "1202447bb1432ce281ef8636be65cdaf21e2ad744aaab5f3c7218a064ee35850",
  "2.1.0": "2e01ffeee734f1d6bb65e8b2c48851fd50df615f8bea4bee6e67c1c519abccab",
  "2.2.0": "f46abfb32913687b815300b9c2a9504970e28ce094501b8d45c71d2397f7d2a8",
  "2.3.0": "bd5fc385d877aabe2383ddeeb931589602b504cb5ae63fcf2104d824a52f468e",
};

const vendorDir = path.join(__dirname, "vendor");
const isWin = process.platform === "win32";
const dest = path.join(vendorDir, isWin ? "psqc.exe" : "psqc");
const url = `https://github.com/yxpil/psqc/releases/download/v${pkg.version}/psqc.exe`;

function fail(message) {
  console.error(`\n[psqc] ${message}\n`);
  // 不阻断安装：cargo 用户与手动下载的用户仍可继续，只是 npx psqc 会提示缺失
  process.exit(0);
}

if (process.env.PSQC_SKIP_DOWNLOAD) {
  console.log("[psqc] 已跳过二进制下载（PSQC_SKIP_DOWNLOAD）");
  process.exit(0);
}

if (!isWin || process.arch !== "x64") {
  fail(
    `当前 Release 只提供 Windows x64 二进制（本机 ${process.platform}/${process.arch}）。\n` +
      "其他平台请用：cargo install --git https://github.com/yxpil/psqc"
  );
}

function fetch(url, redirects = 5) {
  return new Promise((resolve, reject) => {
    https
      .get(url, { headers: { "user-agent": "psqc-npm-installer" } }, (res) => {
        const { statusCode, headers } = res;
        if (statusCode >= 300 && statusCode < 400 && headers.location && redirects > 0) {
          res.resume();
          resolve(fetch(headers.location, redirects - 1));
          return;
        }
        if (statusCode !== 200) {
          reject(new Error(`HTTP ${statusCode} · ${url}`));
          return;
        }
        const chunks = [];
        res.on("data", (c) => chunks.push(c));
        res.on("end", () => resolve(Buffer.concat(chunks)));
        res.on("error", reject);
      })
      .on("error", reject);
  });
}

(async () => {
  try {
    fs.mkdirSync(vendorDir, { recursive: true });
    if (fs.existsSync(dest)) {
      console.log("[psqc] 二进制已存在，跳过下载");
      return;
    }

    console.log(`[psqc] 下载 ${pkg.version} …`);
    const buf = await fetch(url);

    const expected = SHAS[pkg.version];
    if (expected) {
      const actual = crypto.createHash("sha256").update(buf).digest("hex");
      if (actual !== expected) {
        throw new Error(`SHA256 不匹配：期望 ${expected}，实际 ${actual}`);
      }
    }

    fs.writeFileSync(dest, buf, { mode: 0o755 });
    console.log(`[psqc] 就绪：${dest}`);
  } catch (err) {
    fail(
      `下载失败：${err.message}\n` +
        `可手动下载：${url}\n` +
        "或从源码构建：cargo install --git https://github.com/yxpil/psqc"
    );
  }
})();
