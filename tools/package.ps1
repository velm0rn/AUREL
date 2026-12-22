# Builds the release version and packs it into dist\AUREL-setup.exe.  Usage: tools\package.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is required: winget install JRSoftware.InnoSetup' }

& "$PSScriptRoot\build.ps1" -Release
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(.+)"').Groups[1].Value
& $iscc /Qp "/DAppVersion=$version" "/DSource=$env:USERPROFILE\.aurel-build\target\release" "$root\installer\aurel.iss"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Get-Item "$root\dist\AUREL-setup.exe"
