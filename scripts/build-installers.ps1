# 构建 Windows 安装包（NSIS + Inno Setup）
# 默认使用当前仓库已编译的 release exe，把 exe、templates 和 TOML 配置放进临时 staging，
# 再分别调用 makensis / ISCC。输出到 dist/，不修改源码目录里的模板。
#
# 用法：
#   pwsh -File scripts/build-installers.ps1
#   pwsh -File scripts/build-installers.ps1 -Version 2.9.0 -Exe target\release\psqc.exe

param(
    [string]$Version = "",
    [string]$Exe = "",
    [string]$Target = "x86_64-pc-windows-msvc",
    [string]$OutDir = "",
    [string]$NsisOutName = "",
    [string]$InnoOutName = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $repo

if (-not $Version) {
    $cargoToml = Get-Content -LiteralPath (Join-Path $repo 'Cargo.toml') -Raw
    if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        throw "无法从 Cargo.toml 读取版本号"
    }
}

$candidates = @()
if ($Exe) {
    $candidates += $Exe
}
$candidates += @(
    (Join-Path $repo "target\$Target\release\psqc.exe"),
    (Join-Path $repo 'target\release\psqc.exe')
)
$exePath = $candidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1

if (-not $exePath) {
    if ($SkipBuild) {
        throw "找不到 psqc.exe，且指定了 -SkipBuild。请先 cargo build --release。"
    }
    Write-Host "未找到 release exe，开始编译..." -ForegroundColor Cyan
    cargo build --release --locked --target $Target
    if ($LASTEXITCODE -ne 0) { throw "cargo build 失败" }
    $exePath = Join-Path $repo "target\$Target\release\psqc.exe"
    if (-not (Test-Path -LiteralPath $exePath)) {
        $exePath = Join-Path $repo 'target\release\psqc.exe'
    }
}
if (-not (Test-Path -LiteralPath $exePath)) { throw "找不到 psqc.exe：$exePath" }
$exePath = (Resolve-Path -LiteralPath $exePath).Path

if (-not $OutDir) { $OutDir = Join-Path $repo 'dist' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path -LiteralPath $OutDir).Path

if (-not $NsisOutName) { $NsisOutName = "psqc-$Version-windows-x64-setup.exe" }
if (-not $InnoOutName) { $InnoOutName = "psqc-$Version-windows-x64-inno-setup.exe" }

$stage = Join-Path $repo 'dist\installer-stage'
if (Test-Path -LiteralPath $stage) {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item -LiteralPath $exePath -Destination (Join-Path $stage 'psqc.exe') -Force
foreach ($item in @('templates', 'psqc.toml', 'dependencies.toml', 'errors.toml', 'README.md', 'LICENSE')) {
    $src = Join-Path $repo $item
    if (-not (Test-Path -LiteralPath $src)) { throw "缺少安装内容：$item" }
    Copy-Item -LiteralPath $src -Destination $stage -Recurse -Force
}

function Find-Tool {
    param([string[]]$Names, [string[]]$Paths)
    foreach ($name in $Names) {
        $cmd = Get-Command $name -ErrorAction SilentlyContinue
        if ($cmd) { return $cmd.Source }
    }
    foreach ($path in $Paths) {
        if (Test-Path -LiteralPath $path) { return $path }
    }
    return $null
}

$makensis = Find-Tool -Names @('makensis') -Paths @(
    'C:\Program Files (x86)\NSIS\makensis.exe',
    'C:\Program Files\NSIS\makensis.exe'
)
$iscc = Find-Tool -Names @('iscc') -Paths @(
    'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
    'C:\Program Files\Inno Setup 6\ISCC.exe'
)

if (-not $makensis) {
    throw "找不到 makensis。请安装 NSIS：winget install NSIS.NSIS"
}
if (-not $iscc) {
    throw "找不到 ISCC.exe。请安装 Inno Setup 6：winget install JRSoftware.InnoSetup"
}

$nsisOut = Join-Path $OutDir $NsisOutName
$innoOut = Join-Path $OutDir $InnoOutName

Write-Host "NSIS  -> $nsisOut" -ForegroundColor Cyan
& $makensis "/DVERSION=$Version" "/DSOURCE=$stage" "/DOUTFILE=$nsisOut" (Join-Path $repo 'installer\psqc.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis 失败（退出码 $LASTEXITCODE）" }

Write-Host "Inno  -> $innoOut" -ForegroundColor Cyan
$innoBase = [System.IO.Path]::GetFileNameWithoutExtension($InnoOutName)
$languageFile = Join-Path $repo 'installer\ChineseSimplified.isl'
& $iscc "/DMyAppVersion=$Version" "/DSourceDir=$stage" "/DOutputDir=$OutDir" "/DOutputBaseFilename=$innoBase" "/DLanguageFile=$languageFile" (Join-Path $repo 'installer\psqc.iss')
if ($LASTEXITCODE -ne 0) { throw "ISCC 失败（退出码 $LASTEXITCODE）" }

# staging 只是打包中间产物，发布时不应混进 dist。
Remove-Item -LiteralPath $stage -Recurse -Force

Write-Host ""
Get-ChildItem -LiteralPath $OutDir -Filter 'psqc-*.exe' | Select-Object Name, Length, LastWriteTime
Write-Host "安装包构建完成。" -ForegroundColor Green
