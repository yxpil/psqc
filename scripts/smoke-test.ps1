# 冒烟测试：逐个生成全部模板，检查文件数量与残留占位符
# 用法：powershell -ExecutionPolicy Bypass -File scripts/smoke-test.ps1

$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 默认按系统代码页解码子进程输出，这里统一成 UTF-8，避免 --json 中文乱码
try {
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
} catch { }
$OutputEncoding = [System.Text.Encoding]::UTF8

$repo = Split-Path -Parent $PSScriptRoot

$installed = Join-Path $env:LOCALAPPDATA 'Programs\psqc\psqc.exe'
if (Test-Path $installed) {
    $exe = $installed
} elseif (Get-Command psqc -ErrorAction SilentlyContinue) {
    $exe = 'psqc'
} else {
    Push-Location $repo
    if (-not $env:CARGO_TARGET_DIR) {
        $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'psqc-build'
    }
    cargo build --quiet
    Pop-Location
    $exe = Join-Path $env:CARGO_TARGET_DIR 'release\psqc.exe'
    if (-not (Test-Path $exe)) { $exe = Join-Path $env:CARGO_TARGET_DIR 'debug\psqc.exe' }
}

$out = Join-Path $env:TEMP ("psqc-smoke-" + [guid]::NewGuid().ToString('N').Substring(0, 6))
New-Item -ItemType Directory -Force $out | Out-Null

$failed = 0
$ids = (& $exe list --json | ConvertFrom-Json).id

foreach ($id in $ids) {
    $name = "smoke-$id"
    & $exe new $id $name --dir $out --no-tree | Out-Null
    $code = $LASTEXITCODE
    $dir = Join-Path $out $name
    if ($code -ne 0 -or -not (Test-Path $dir)) {
        Write-Host ("[FAIL] {0} exit={1}" -f $id, $code) -ForegroundColor Red
        $failed++
        continue
    }
    $files = (Get-ChildItem $dir -Recurse -File).Count
    # -CaseSensitive：避免把 C 宏 PROJECT_NAME 之类的大写标识误判成未渲染的 {{project_name}}
    $leftover = Get-ChildItem $dir -Recurse -File |
        Select-String -Pattern 'project_name|package_path|artifact_id|\{\{package\}\}' -List -CaseSensitive
    $status = if ($leftover) { 'LEFTOVER' } else { 'ok' }
    if ($leftover) { $failed++ }
    Write-Host ("[{0,-8}] {1,-16} files={2}" -f $status, $id, $files)
}

if ($failed -gt 0) {
    Write-Host "$failed 个模板存在问题" -ForegroundColor Red
    exit 1
}
Write-Host "全部模板生成正常：$out" -ForegroundColor Green
