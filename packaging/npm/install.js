#!/usr/bin/env node
// 安装后从 GitHub Release 拉取对应平台的 psqc 可执行文件，并校验 SHA256。
"use strict";

const fs = require("fs");
const path = require("path");
const https = require("https");
const crypto = require("crypto");
const { execFileSync } = require("child_process");

const pkg = require("./package.json");

// 2.8.0 起四平台都有独立资产；更早的版本只有 Windows x64。
const SHAS = {
  "2.0.0": "1202447bb1432ce281ef8636be65cdaf21e2ad744aaab5f3c7218a064ee35850",
  "2.1.0": "2e01ffeee734f1d6bb65e8b2c48851fd50df615f8bea4bee6e67c1c519abccab",
  "2.2.0": "f46abfb32913687b815300b9c2a9504970e28ce094501b8d45c71d2397f7d2a8",
  "2.4.0": "f27954c4f9cef554f6835efc61a0756a43db70d8702cce969d5af49760062175",
  "2.5.0": "6a16f5581dc96196981b7df997234cec54e7106d63e0e9ff2c9e26c37c470a52",
  "2.6.0": "29083a9a433f93c81155ff5ffdfb62a91370491dacc8514a9d14c5bdec6fd1d1",
  "2.7.0": "816eab6a7881e40ce7b228e8f019aae8f619c1f0d45255443c01612e5a4145fb",
  "2.9.0": {
    "win32-x64": "79551e6c6b6d6878bdcd3dc55a759fe2697e5b244ca5f8e9037f1869f9ce5ea2",
    "darwin-arm64": "ccbdef269a07db3c0eafb62cd8c3d8152559ae76fbfad89d3c01e46785993dc3",
    "darwin-x64": "a0689ee77b5a14ba1837cea170e5f8cb86c2819b76113c7c2eb5e9e07e56d2a9",
    "linux-x64": "182c5acd8c7a1e3231298da666df520e290546a0e06b405ba0648cae00f87c2c",
  },
  "2.8.1": {
    "win32-x64": "524ecfb779a98b137cd0dbfe5231fb2670944522622a498deaff98781a83259d",
    "darwin-arm64": "2bd4c08db562d47a362b9b8c87beed3d310b4e52f9a34a8546fa4b373b6dd364",
    "darwin-x64": "dcc2c2179b6e47441e3530d354cbb7e543cc9b9b8d0c4ab2dbfc382ebcd2d97c",
    "linux-x64": "f553cf8bd18bc601ec3180e360e25f7f1ba1f52411773355161d901f12bd1640",
  },
  "2.8.0": {
    "win32-x64": "4898ae21cdb8bf51eae645e6d186fb24b111868e92465ccd10a04654e8b99e3f",
    "darwin-arm64": "88131b39882ceba4df3b893bc0ae5a0a02814ea4f4a2babf8142577c95d4fdb2",
    "darwin-x64": "e769688a0ab093ff650b3e7dd9cea6c8bd01d9795a8173c04d6329c8b01002f1",
    "linux-x64": "8c08106dbbd53e23b8117c702f6fa80c28b3083ba020cef785a79e6bca67d012",
  },
};

const TARGETS = {
  "win32-x64": {
    asset: "psqc-x86_64-pc-windows-msvc.zip",
    bin: "psqc.exe",
    kind: "zip",
  },
  "darwin-arm64": {
    asset: "psqc-aarch64-apple-darwin.tar.gz",
    bin: "psqc",
    kind: "tar",
  },
  "darwin-x64": {
    asset: "psqc-x86_64-apple-darwin.tar.gz",
    bin: "psqc",
    kind: "tar",
  },
  "linux-x64": {
    asset: "psqc-x86_64-unknown-linux-musl.tar.gz",
    bin: "psqc",
    kind: "tar",
  },
};

const key = `${process.platform}-${process.arch}`;
const target = TARGETS[key];
const vendorDir = path.join(__dirname, "vendor");
const dest = path.join(vendorDir, target ? target.bin : "psqc");
const url = target
  ? `https://github.com/yxpil/psqc/releases/download/v${pkg.version}/${target.asset}`
  : "";

function fail(message) {
  console.error(`\n[psqc] ${message}\n`);
  // 不阻断安装：cargo 用户与手动下载的用户仍可继续，只是 npx psqc 会提示缺失
  process.exit(0);
}

if (process.env.PSQC_SKIP_DOWNLOAD) {
  console.log("[psqc] 已跳过二进制下载（PSQC_SKIP_DOWNLOAD）");
  process.exit(0);
}

if (!target) {
  fail(
    `当前平台没有预编译包（${process.platform}/${process.arch}）。\n` +
      "请用：cargo install --git https://github.com/yxpil/psqc\n" +
      "或从 Release 下载源码包自行构建。"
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

function expectedSha() {
  const entry = SHAS[pkg.version];
  if (typeof entry === "string") return entry;
  return entry ? entry[key] : undefined;
}

function extract(archive) {
  if (target.kind === "zip") {
    execFileSync(
      "powershell",
      [
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        `Expand-Archive -LiteralPath '${archive.replace(/'/g, "''")}' -DestinationPath '${vendorDir.replace(/'/g, "''")}' -Force`,
      ],
      { stdio: "inherit" }
    );
    return;
  }
  execFileSync("tar", ["-xzf", archive, "-C", vendorDir], { stdio: "inherit" });
}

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

// 把包内 templates/ 和默认配置放到 exe 旁边，用户可以直接编辑。
function installTemplates() {
  const src = path.join(__dirname, "templates");
  const dst = path.join(vendorDir, "templates");
  if (!fs.existsSync(src)) {
    console.log("[psqc] 包内没有 templates/，跳过模板同步");
    return;
  }
  copyDir(src, dst);
  for (const name of ["psqc.toml", "dependencies.toml", "errors.toml"]) {
    const from = path.join(__dirname, name);
    if (fs.existsSync(from)) {
      fs.copyFileSync(from, path.join(vendorDir, name));
    }
  }
  console.log(`[psqc] 模板已就绪：${dst}`);
}

(async () => {
  try {
    fs.mkdirSync(vendorDir, { recursive: true });
    installTemplates();
    if (fs.existsSync(dest)) {
      console.log("[psqc] 二进制已存在，跳过下载");
      return;
    }

    console.log(`[psqc] 下载 ${pkg.version} · ${key} …`);
    const buf = await fetch(url);

    const expected = expectedSha();
    if (expected) {
      const actual = crypto.createHash("sha256").update(buf).digest("hex");
      if (actual !== expected) {
        throw new Error(`SHA256 不匹配：期望 ${expected}，实际 ${actual}`);
      }
    }

    const archive = path.join(vendorDir, `psqc-download.${target.kind === "zip" ? "zip" : "tar.gz"}`);
    fs.writeFileSync(archive, buf);
    try {
      extract(archive);
    } finally {
      try {
        fs.unlinkSync(archive);
      } catch {}
    }

    if (!fs.existsSync(dest)) {
      throw new Error(`解压后没有找到 ${dest}`);
    }
    if (process.platform !== "win32") {
      fs.chmodSync(dest, 0o755);
    }
    console.log(`[psqc] 就绪：${dest}`);
  } catch (err) {
    fail(
      `下载失败：${err.message}\n` +
        `可手动下载：${url || "https://github.com/yxpil/psqc/releases"}\n` +
        "或从源码构建：cargo install --git https://github.com/yxpil/psqc"
    );
  }
})();
