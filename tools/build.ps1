# Builds AUREL and prints the path of aurel.exe.  Usage: tools\build.ps1 [-Release] [-Test] [-Run]
param([switch]$Release, [switch]$Test, [switch]$Run)
$ErrorActionPreference = 'Stop'

# Build files go to a short folder on the internal drive: CEF's build breaks on long paths,
# and compiling on a USB stick fails with read errors.
$root = Split-Path $PSScriptRoot
$build = "$env:USERPROFILE\.aurel-build"
$env:CARGO_TARGET_DIR = "$build\target"
$env:CEF_PATH = "$build\cef"
New-Item -ItemType Directory -Force $env:CEF_PATH | Out-Null

$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * `
    -requires Microsoft.VisualStudio.Component.VC.CMake.Project -property installationPath
if (-not $vs) { throw 'Visual Studio Build Tools with C++ and CMake are required. See docs/BUILD.md.' }
$cmake = "$vs\Common7\IDE\CommonExtensions\Microsoft\CMake"
$env:PATH = "$env:USERPROFILE\.cargo\bin;$cmake\CMake\bin;$cmake\Ninja;$env:PATH"

Push-Location $root
# Windows PowerShell turns redirected progress output into errors; exit codes are checked instead.
$ErrorActionPreference = 'Continue'
try {
    $mode = @(if ($Release) { '--release' })
    $out = "$env:CARGO_TARGET_DIR\$(if ($Release) { 'release' } else { 'debug' })"
    if ($Test) { cargo test --workspace @mode; if ($LASTEXITCODE) { exit $LASTEXITCODE } }
    cargo build -p aurel @mode; if ($LASTEXITCODE) { exit $LASTEXITCODE }
    # CEF's signed launcher loads the DLL with its own name and sets up the sandbox.
    Copy-Item "$out\bootstrap.exe" "$out\aurel.exe" -Force -ErrorAction Stop
    "$out\aurel.exe"
    if ($Run) { Start-Process "$out\aurel.exe" }
} finally { Pop-Location }
