# Makes the test clips in bench/media with the FFmpeg of vendor/ffmpeg: a moving test
# pattern (testsrc2) and a 440 Hz tone, so nobody has rights over them. The clips are
# not in git: run this to make them again.
#
# Usage: powershell -File tools/make_media.ps1 [-Force] [-SkipLong]
#   -Force     makes again the clips that are already there
#   -SkipLong  leaves out the two 10 minute clips, used only to measure
#
# Needs an NVIDIA GPU: an LGPL build has no libx264 or libx265, so H.264 and HEVC
# come from NVENC. About 2.5 GB with the long clips, which take several minutes.
# The video bit rates are fixed here (NVENC's default, 2 Mb/s, is far from real files):
# 1080p 8 Mb/s, 4K 30 20 Mb/s, 4K 60 25 Mb/s.
param(
    [switch]$Force,
    [switch]$SkipLong
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)

$ffmpeg = Join-Path (Get-Location) 'vendor\ffmpeg\bin\ffmpeg.exe'
if (-not (Test-Path $ffmpeg)) { throw 'run tools/get_ffmpeg.ps1 first' }
$media = Join-Path (Get-Location) 'bench\media'
New-Item -ItemType Directory -Force $media | Out-Null

$encoders = @{}
foreach ($line in (& $ffmpeg -hide_banner -encoders)) {
    if ($line -match '^\s[VAS]\S{5}\s(\S+)') { $encoders[$Matches[1]] = $true }
}

$script:failed = @()

# The first of these encoders that the build has, or $null.
function Find-Encoder([string[]]$names) {
    foreach ($name in $names) { if ($encoders[$name]) { return $name } }
    return $null
}

# Runs ffmpeg into a temporary file and renames it, so a half made clip never counts.
function New-Clip([string]$name, [string[]]$needs, [string[]]$arguments) {
    $target = Join-Path $media $name
    if ((Test-Path $target) -and -not $Force) { Write-Output "kept    $name"; return }
    $missing = @($needs | Where-Object { -not $_ -or -not $encoders[$_] })
    if ($missing.Count -gt 0) {
        $script:failed += "${name}: the build lacks an encoder it needs"
        return
    }
    $partial = Join-Path $media ('partial-' + $name)
    $started = Get-Date
    & $ffmpeg -hide_banner -loglevel error -nostdin -y @arguments $partial
    if ($LASTEXITCODE -ne 0) {
        if (Test-Path $partial) { Remove-Item $partial }
        $script:failed += "${name}: ffmpeg failed with code $LASTEXITCODE"
        return
    }
    Move-Item -Force $partial $target
    $size = (Get-Item $target).Length / 1MB
    Write-Output ('made    {0}  {1:N1} MB  {2:N0} s' -f $name, $size, ((Get-Date) - $started).TotalSeconds)
}

function Get-Pattern([string]$size, [string]$rate, [int]$seconds) {
    @('-f', 'lavfi', '-i', "testsrc2=size=${size}:rate=${rate}:duration=$seconds")
}

function Get-Tone([int]$seconds) {
    @('-f', 'lavfi', '-i', "sine=frequency=440:sample_rate=48000:duration=$seconds")
}

# H.264 8 bit 4:2:0 from NVENC, as nearly every H.264 file is.
$h264 = @('-c:v', 'h264_nvenc', '-pix_fmt', 'yuv420p', '-b:v', '8M')
$hevc10 = @('-c:v', 'hevc_nvenc', '-profile:v', 'main10', '-pix_fmt', 'p010le')
$aac = @('-c:a', 'aac', '-b:a', '160k')

foreach ($rate in 24, 30, 60) {
    New-Clip "h264_1080p$rate.mp4" @('h264_nvenc', 'aac') (
        (Get-Pattern '1920x1080' $rate 30) + (Get-Tone 30) + $h264 + $aac)
}

New-Clip 'hevc10_2160p30.mkv' @('hevc_nvenc', 'ac3') (
    (Get-Pattern '3840x2160' 30 30) + (Get-Tone 30) + $hevc10 + @('-b:v', '20M',
        '-af', 'aformat=channel_layouts=5.1', '-c:a', 'ac3', '-b:a', '448k'))

$vp9 = Find-Encoder 'libvpx-vp9', 'vp9_qsv'
New-Clip 'vp9_1080p30.webm' @($vp9, 'libopus') (
    (Get-Pattern '1920x1080' 30 30) + (Get-Tone 30) + @('-c:v', $vp9, '-pix_fmt', 'yuv420p',
        '-b:v', '6M', '-deadline', 'realtime', '-cpu-used', '6', '-row-mt', '1', '-c:a', 'libopus'))

$av1 = Find-Encoder 'libsvtav1', 'libaom-av1'
New-Clip 'av1_1080p30.mkv' @($av1, 'flac') (
    (Get-Pattern '1920x1080' 30 30) + (Get-Tone 30) + @('-c:v', $av1, '-pix_fmt', 'yuv420p',
        '-b:v', '4M', '-c:a', 'flac'))

# Real interlacing, top field first: a 50 fps source gives one field of each frame in
# turn and the two are woven, so the fields differ in time (setfield alone would only
# mark a progressive picture). `-top 1` is deprecated: `setfield` replaces it.
New-Clip 'mpeg2_576i25.ts' @('mpeg2video', 'mp2') (
    (Get-Pattern '720x576' 50 30) + (Get-Tone 30) + @(
        '-vf', "setfield=tff,separatefields,select='eq(mod(n,4),0)+eq(mod(n,4),3)',weave=first_field=top,setfield=tff",
        '-r', '25', '-c:v', 'mpeg2video', '-flags', '+ilme+ildct', '-pix_fmt', 'yuv420p', '-b:v', '6M',
        '-c:a', 'mp2'))

$mp3 = Find-Encoder 'libmp3lame', 'mp2'
New-Clip 'mpeg4_480p.avi' @('mpeg4', $mp3) (
    (Get-Pattern '854x480' 30 30) + (Get-Tone 30) + @('-c:v', 'mpeg4', '-b:v', '2M', '-c:a', $mp3))

New-Clip 'aac71_1080p24.mkv' @('h264_nvenc', 'aac') (
    (Get-Pattern '1920x1080' 24 30) + (Get-Tone 30) + $h264 + @(
        '-af', 'aformat=channel_layouts=7.1', '-c:a', 'aac', '-b:a', '512k'))

# Variable frame rate: the gaps between frames alternate between short, normal and long.
New-Clip 'vfr_1080p.mkv' @('h264_nvenc', 'aac') (
    (Get-Pattern '1920x1080' 30 30) + (Get-Tone 30) + @(
        # Both the filter and the encoder count in milliseconds: in testsrc2's 1/30 s the
        # gaps would be rounded back to even ones.
        '-vf', "settb=1/1000,setpts='(N+0.4*sin(N*0.7)+0.5*gt(mod(N,17),8))/30/TB'", '-fps_mode', 'vfr',
        '-enc_time_base:v', '1/1000') +
    $h264 + $aac)

# A display matrix of 90 degrees (the old `rotate` tag is gone in FFmpeg 8): the
# straight clip is copied into a new file that carries the matrix.
$upright = Join-Path $media 'h264_1080p30.mp4'
if (Test-Path $upright) {
    New-Clip 'rot90_1080p.mp4' @() @('-display_rotation', '90', '-i', $upright, '-c', 'copy')
} else {
    $script:failed += 'rot90_1080p.mp4: h264_1080p30.mp4 is not there to copy'
}

New-Clip 'anamorphic_576p.mkv' @('mpeg2video', 'ac3') (
    (Get-Pattern '720x576' 25 30) + (Get-Tone 30) + @('-vf', 'setsar=16/15', '-c:v', 'mpeg2video',
        '-pix_fmt', 'yuv420p', '-b:v', '6M', '-c:a', 'ac3'))

# Marked as HDR10 (BT.2020, PQ). The picture is the same test pattern; there is no
# mastering display metadata.
New-Clip 'hdr10_2160p.mkv' @('hevc_nvenc', 'aac') (
    (Get-Pattern '3840x2160' 30 30) + (Get-Tone 30) + @(
        '-vf', 'format=p010le,setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc:range=tv') +
    $hevc10 + @('-b:v', '20M', '-color_primaries', 'bt2020', '-color_trc', 'smpte2084',
        '-colorspace', 'bt2020nc', '-color_range', 'tv') + $aac)

New-Clip 'noaudio_1080p30.mp4' @('h264_nvenc') ((Get-Pattern '1920x1080' 30 30) + $h264)

New-Clip 'audioonly.flac' @('flac') ((Get-Tone 30) + @('-c:a', 'flac'))

# The first half of the bytes of a good MP4: its index is at the end, so it is lost.
$source = Join-Path $media 'h264_1080p30.mp4'
$truncated = Join-Path $media 'truncated.mp4'
if ((Test-Path $truncated) -and -not $Force) {
    Write-Output 'kept    truncated.mp4'
} elseif (Test-Path $source) {
    $bytes = [IO.File]::ReadAllBytes($source)
    $half = New-Object byte[] ([int][Math]::Floor($bytes.Length / 2))
    [Array]::Copy($bytes, $half, $half.Length)
    [IO.File]::WriteAllBytes($truncated, $half)
    Write-Output 'made    truncated.mp4'
} else {
    $script:failed += 'truncated.mp4: h264_1080p30.mp4 is not there to cut'
}

if (-not $SkipLong) {
    New-Clip 'long_h264_1080p24.mp4' @('h264_nvenc', 'aac') (
        (Get-Pattern '1920x1080' 24 600) + (Get-Tone 600) + $h264 + $aac)
    # 10 bit: the measuring scenario that plays it is hevc10_2160p60.
    New-Clip 'long_hevc_2160p60.mkv' @('hevc_nvenc', 'aac') (
        (Get-Pattern '3840x2160' 60 600) + (Get-Tone 600) + $hevc10 + @('-b:v', '25M') + $aac)
}

if ($script:failed.Count -gt 0) {
    Write-Output 'could not make:'
    $script:failed | ForEach-Object { Write-Output "  $_" }
    exit 1
}
Write-Output 'all the clips are there'
