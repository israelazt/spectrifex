//! The colours of the video processor against those of FFmpeg's own converter,
//! which runs in the tool `ffmpeg.exe`, never in Spectrifex. Only here is a
//! frame read back from the GPU.

use std::path::{Path, PathBuf};
use std::process::Command;

use spectrifex_domain::color::{color_space, ColorSpaceId};
use spectrifex_domain::media::StreamKind;

use super::*;
use crate::session::first_frame;
use crate::test_media::sample;

/// How far a channel may be from the reference.
const TOLERANCE: u8 = 3;
/// The share of pixels that must be within it.
const WANTED: f64 = 0.99;

fn texture(gpu: &Gpu, size: (u32, u32), staging: bool) -> ID3D11Texture2D {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: size.0,
        Height: size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if staging {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: if staging {
            0
        } else {
            D3D11_BIND_RENDER_TARGET.0 as u32
        },
        CPUAccessFlags: if staging {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: a complete descriptor and an out pointer.
    unsafe { gpu.device.CreateTexture2D(&desc, None, Some(&mut texture)) }.unwrap();
    texture.unwrap()
}

/// The pixels of a BGRA texture, row after row.
fn read_back(gpu: &Gpu, drawn: &ID3D11Texture2D, size: (u32, u32)) -> Vec<u8> {
    let staging = texture(gpu, size, true);
    let row = size.0 as usize * 4;
    let mut pixels = Vec::with_capacity(row * size.1 as usize);
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: two textures of the same size and format; the staging one is read
    // while mapped, within its rows.
    unsafe {
        gpu.context.CopyResource(&staging, drawn);
        gpu.context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .unwrap();
        for y in 0..size.1 as usize {
            let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
            pixels.extend_from_slice(std::slice::from_raw_parts(start, row));
        }
        gpu.context.Unmap(&staging, 0);
    }
    pixels
}

/// The first frame as `ffmpeg.exe` converts it, without turning or scaling it.
fn reference(path: &Path, color: ColorSpaceId) -> Vec<u8> {
    let ffmpeg =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/ffmpeg/bin/ffmpeg.exe");
    let (matrix, range) = match color {
        ColorSpaceId::Bt601Limited => ("bt601", "limited"),
        ColorSpaceId::Bt709Limited => ("bt709", "limited"),
        other => panic!("no reference for {other:?}"),
    };
    // The converter of the plan, with its own defaults.
    let filter = format!("scale=in_color_matrix={matrix}:in_range={range}:out_range=full");
    let output = Command::new(ffmpeg)
        .args(["-v", "error", "-noautorotate", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", &filter])
        .args(["-pix_fmt", "bgra", "-f", "rawvideo", "-"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    output.stdout
}

/// The share of pixels whose three colours are all within the tolerance, and
/// the mean difference of a channel.
fn compare(ours: &[u8], theirs: &[u8]) -> (f64, f64) {
    assert_eq!(ours.len(), theirs.len(), "the pictures differ in size");
    let mut within = 0usize;
    let mut total = 0u64;
    for (a, b) in ours.chunks(4).zip(theirs.chunks(4)) {
        let mut worst = 0;
        for channel in 0..3 {
            let apart = a[channel].abs_diff(b[channel]);
            total += u64::from(apart);
            worst = worst.max(apart);
        }
        within += usize::from(worst <= TOLERANCE);
    }
    let pixels = (ours.len() / 4) as f64;
    (within as f64 / pixels, total as f64 / (pixels * 3.0))
}

/// Draws the first frame of a clip at its own size and compares it.
fn share_within_tolerance(painter: &mut VideoPainter, gpu: &Arc<Gpu>, clip: &str) -> f64 {
    let path = sample(clip);
    let (frame, info) = first_frame(&path, gpu).unwrap();
    let color = info
        .streams
        .iter()
        .find_map(|s| match &s.kind {
            StreamKind::Video(v) => Some(color_space(&v.color, v.size.height)),
            _ => None,
        })
        .unwrap();
    let size = frame.size;
    let drawn = texture(gpu, size, false);
    let (surface, slice) = frame.surface();
    let picture = Picture {
        texture: surface,
        slice,
        size,
        color,
    };
    let whole = Rect {
        x: 0,
        y: 0,
        width: size.0,
        height: size.1,
    };
    painter.forget_targets();
    painter
        .paint(&picture, &Target::new(drawn.clone(), size), whole)
        .unwrap();
    let (share, mean) = compare(&read_back(gpu, &drawn, size), &reference(&path, color));
    eprintln!(
        "{clip}: {color:?}, {:.3} % within ±{TOLERANCE}, mean difference {mean:.3}",
        share * 100.0
    );
    share
}

#[test]
#[ignore = "needs bench/media and a GPU (tools/media_tests.ps1)"]
fn the_colours_match_those_of_ffmpeg_on_every_video_clip() {
    const CLIPS: [&str; 13] = [
        "aac71_1080p24.mkv",
        "anamorphic_576p.mkv",
        "av1_1080p30.mkv",
        "h264_1080p24.mp4",
        "h264_1080p30.mp4",
        "h264_1080p60.mp4",
        "hevc10_2160p30.mkv",
        "mpeg2_576i25.ts",
        "mpeg4_480p.avi",
        "noaudio_1080p30.mp4",
        "rot90_1080p.mp4",
        "vfr_1080p.mkv",
        "vp9_1080p30.webm",
    ];
    let gpu = Arc::new(Gpu::new().unwrap());
    let mut painter = VideoPainter::new(Arc::clone(&gpu));
    let failed: Vec<&str> = CLIPS
        .into_iter()
        .filter(|clip| share_within_tolerance(&mut painter, &gpu, clip) < WANTED)
        .collect();
    assert!(failed.is_empty(), "off in {failed:?}");
}
