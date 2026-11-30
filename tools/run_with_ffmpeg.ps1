# Runs a program with the FFmpeg DLLs of vendor/ffmpeg on the PATH of this process only.
# Usage: powershell -File tools/run_with_ffmpeg.ps1 <exe> [arguments...]
$ErrorActionPreference = 'Stop'
if ($args.Count -lt 1) { throw 'usage: run_with_ffmpeg.ps1 <exe> [arguments...]' }
$bin = Join-Path (Split-Path $PSScriptRoot -Parent) 'vendor\ffmpeg\bin'
if (-not (Test-Path $bin)) { throw 'run tools/get_ffmpeg.ps1 first' }
$env:PATH = "$bin;$env:PATH"
$program = $args[0]
$rest = @($args | Select-Object -Skip 1)
& $program @rest
exit $LASTEXITCODE
