# Writes crates/spectrifex-ffmpeg-sys/src/bindings.rs from the headers in vendor/ffmpeg.
# Run it only when tools/ffmpeg.lock changes; building Spectrifex does not need clang.
# Needs LLVM (libclang) and `cargo install bindgen-cli`.
# Usage: powershell -File tools/gen_bindings.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)

if (-not (Test-Path 'vendor/ffmpeg/include')) { throw 'run tools/get_ffmpeg.ps1 first' }
if (-not $env:LIBCLANG_PATH) { $env:LIBCLANG_PATH = Join-Path $env:ProgramFiles 'LLVM\bin' }

# clang needs the C and Windows headers. On its own it takes the newest Visual Studio,
# which may have no C++ tools, so ask for the newest one that has them.
if (-not $env:INCLUDE) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $studio = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $studio) { throw 'no Visual Studio with the C++ build tools was found' }
    $vcvars = Join-Path $studio 'VC\Auxiliary\Build\vcvars64.bat'
    $line = cmd /c "`"$vcvars`" >nul 2>nul && set INCLUDE" | Where-Object { $_ -like 'INCLUDE=*' }
    if (-not $line) { throw "could not read INCLUDE from $vcvars" }
    $env:INCLUDE = $line.Substring('INCLUDE='.Length)
}

$crate = 'crates/spectrifex-ffmpeg-sys'
$arguments = @(
    "$crate/wrapper.h",
    '--output', "$crate/src/bindings.rs",
    '--allowlist-function', '(av|avformat|avcodec|swr|avfilter)_.*',
    '--allowlist-type', '(AV|Swr).*',
    '--allowlist-var', '(AV|FF)_.*',
    # The D3D11 interfaces come from the `windows` crate in platform: here they are opaque.
    '--blocklist-type', 'ID3D11.*',
    # bindgen walks the blocked interfaces' method tables and drags in Direct3D structs
    # that no FFmpeg type uses and that would not compile without those interfaces.
    '--blocklist-type', 'D3D11_.*'
)
foreach ($name in 'ID3D11Device', 'ID3D11DeviceContext', 'ID3D11VideoDevice', 'ID3D11VideoContext', 'ID3D11Texture2D') {
    $arguments += '--raw-line', "pub type $name = ::std::ffi::c_void;"
}
$arguments += '--', '-Ivendor/ffmpeg/include'

& bindgen @arguments
exit $LASTEXITCODE
