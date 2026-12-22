# Build

## Once

1. Visual Studio 2022 Build Tools with MSVC x64, a Windows 11 SDK and "C++ CMake tools for Windows"
2. Rust stable from https://rustup.rs (`x86_64-pc-windows-msvc`)
3. For the installer: `winget install JRSoftware.InnoSetup`

## Every time

    tools\build.ps1 -Run       # build and open
    tools\build.ps1 -Test      # run the tests, then build
    tools\package.ps1          # release build and dist\AUREL-setup.exe

The first build downloads the pinned CEF release (181 MB) and takes several minutes. Later ones take seconds.

- Build files go to `%USERPROFILE%\.aurel-build`, about 2 GB per mode. Delete the folder to start clean.
- Do not move them to a USB stick (read errors) or a long path (CEF's build breaks). Keep them out of OneDrive.
- Low on memory? Set `$env:CARGO_BUILD_JOBS = 4` first.
- Close AUREL before rebuilding the same mode, or the DLL is in use.

## Testing

Set `AUREL_DATA` to another folder to run with a separate profile. Errors are written to `aurel.log` and `cef.log` there.
The normal profile is `%LOCALAPPDATA%\AUREL`.

## Brand assets

    python tools/brand.py            # regenerate logos and icons (needs Pillow and Chrome)
    python tools/check_contrast.py   # fails if theme text drops below 4.5:1

## Not done

The installer is not signed, so Windows SmartScreen warns about an unknown publisher. There is no automatic update:
each CEF security release needs a new build.
