param(
    [switch]$SkipBuild,
    [switch]$SkipInstaller
)

$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $RootDir

$CargoToml = Get-Content (Join-Path $RootDir "Cargo.toml") -Raw
if ($CargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $Version = $Matches[1]
} else {
    throw "Could not read version from Cargo.toml"
}

$Arch = if ([Environment]::Is64BitOperatingSystem) { "x86_64" } else { "x86" }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RootDir "target" }
$DistDir = Join-Path $RootDir "dist"
$BinPath = Join-Path $TargetDir "release\ct-app.exe"
$RuntimeBinPath = Join-Path $TargetDir "release\ct-runtime.exe"
$McpBinPath = Join-Path $TargetDir "release\ct-context-mcp.exe"

if (-not $SkipBuild) {
    Write-Host "==> Building release binaries (ct-app + ct-runtime + ct-context-mcp v$Version, Windows $Arch)..."
    cargo build --release -p ct-app -p ct-context-mcp
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

if (-not (Test-Path $BinPath) -or -not (Test-Path $RuntimeBinPath) -or -not (Test-Path $McpBinPath)) {
    throw "Release binaries not found in $TargetDir\release"
}

New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

$StageDir = Join-Path $DistDir "ct-terminal-$Version-windows-$Arch"
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

Copy-Item $BinPath (Join-Path $StageDir "ct-terminal.exe")
Copy-Item $RuntimeBinPath (Join-Path $StageDir "ct-runtime.exe")
Copy-Item $McpBinPath (Join-Path $StageDir "ct-context-mcp.exe")
Copy-Item (Join-Path $RootDir "assets\icon.png") (Join-Path $StageDir "ct-terminal.png")

$ZipOut = Join-Path $DistDir "ct-terminal-$Version-windows-$Arch.zip"
if (Test-Path $ZipOut) { Remove-Item -Force $ZipOut }
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipOut
Remove-Item -Recurse -Force $StageDir
Write-Host "==> Built Windows portable ZIP: $ZipOut"

if (-not $SkipInstaller) {
    $Iscc = Get-Command iscc -ErrorAction SilentlyContinue
    if ($Iscc) {
        $IssTemplate = Get-Content (Join-Path $RootDir "packaging\windows\ct-terminal.iss") -Raw
        $IssRendered = $IssTemplate `
            -replace "__APP_VERSION__", $Version `
            -replace "__DIST_DIR__", $DistDir `
            -replace "__ARCH__", $Arch `
            -replace "__BIN_PATH__", $BinPath `
            -replace "__RUNTIME_BIN_PATH__", $RuntimeBinPath `
            -replace "__MCP_BIN_PATH__", $McpBinPath
        $TmpIss = Join-Path $env:TEMP "ct-terminal-build.iss"
        Set-Content -Path $TmpIss -Value $IssRendered -Encoding UTF8
        & $Iscc.Source $TmpIss
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Remove-Item -Force $TmpIss
        Write-Host "==> Built Windows installer in $DistDir"
    } else {
        Write-Host "==> Skipping Windows installer (Inno Setup 'iscc' not found; portable ZIP is ready)"
    }
}
