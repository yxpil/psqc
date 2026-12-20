# 安装 psqc 到用户目录并加入 PATH（仅影响当前用户，可撤销）
# 用法：powershell -ExecutionPolicy Bypass -File scripts/install.ps1

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Push-Location $repo

# 仓库放在 OneDrive 时，把构建目录挪到本地磁盘，避免同步上百 MB 中间产物
if (-not $env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'psqc-build'
}

Write-Host "编译 release 版本..." -ForegroundColor Cyan
cargo build --release
if ($LASTEXITCODE -ne 0) { Pop-Location; throw "cargo build 失败" }

$source = Join-Path $env:CARGO_TARGET_DIR 'release\psqc.exe'
if (-not (Test-Path $source)) { $source = Join-Path $env:CARGO_TARGET_DIR 'release/psqc' }

$destDir = Join-Path $env:LOCALAPPDATA 'Programs\psqc'
New-Item -ItemType Directory -Force $destDir | Out-Null
Copy-Item $source -Destination (Join-Path $destDir 'psqc.exe') -Force

# 模板与配置放在 exe 同目录，用户可以直接编辑，不需要重新编译。
foreach ($item in @('templates', 'psqc.toml', 'dependencies.toml', 'errors.toml')) {
    $src = Join-Path $repo $item
    if (Test-Path $src) {
        Copy-Item $src -Destination $destDir -Recurse -Force
    }
}

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($userPath -notlike "*$destDir*") {
    $newPath = if ([string]::IsNullOrWhiteSpace($userPath)) { $destDir } else { "$userPath;$destDir" }
    [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
    Write-Host "已把 $destDir 加入用户 PATH（新开的终端生效）" -ForegroundColor Yellow
} else {
    Write-Host "PATH 中已包含 $destDir"
}

$env:Path = "$destDir;$env:Path"
Write-Host ""
& (Join-Path $destDir 'psqc.exe') --version
Write-Host "安装完成：psqc 现在可以在任意终端直接使用" -ForegroundColor Green
Write-Host "卸载：删除 $destDir，并从用户 PATH 中移除该目录" -ForegroundColor DarkGray
Pop-Location
