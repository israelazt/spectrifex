# Runs the tests that need a GPU and the test clips of bench/media (they are #[ignore], so
# the CI never runs them). Make the clips first with tools/make_media.ps1.
# Usage: powershell -File tools/media_tests.ps1 [-Filter name] [-Release]
param(
    [string]$Filter = '',
    [switch]$Release
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
if (-not (Test-Path 'bench/media')) { throw 'run tools/make_media.ps1 first' }
$arguments = @('test', '-p', 'spectrifex-platform', '--lib')
if ($Release) { $arguments += '--release' }
$arguments += '--'
if ($Filter) { $arguments += $Filter }
# One at a time: they measure memory and time, and share the GPU.
$arguments += '--ignored', '--nocapture', '--test-threads=1'
& cargo @arguments
exit $LASTEXITCODE
