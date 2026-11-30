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
/// The share of the pixels of the flat areas that must be within it.
const WANTED_FLAT: f64 = 0.99;
/// How far apart a channel may be on the whole picture, on average. The video
/// processor and FFmpeg rebuild the colour of sharp edges differently, so only
/// the average of those is held.
const MAX_MEAN: f64 = 3.0;
/// How far the neighbours looked at to call a pixel flat are.
const REACH: usize = 3;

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

/// How alike two pictures are.
struct Likeness {
    /// The share of the picture the reference is flat in.
    flat: f64,
    /// The share of those pixels whose three colours are within the tolerance.
    flat_within: f64,
    /// The mean difference of a channel, over every pixel.
    mean: f64,
}

/// How far apart the worst channel of the pixel at `at` is.
fn worst(a: &[u8], b: &[u8], at: usize) -> u8 {
    (0..3)
        .map(|c| a[at + c].abs_diff(b[at + c]))
        .max()
        .unwrap_or(0)
}

/// Whether the picture hardly changes around a pixel at least `REACH` in from
/// every side.
fn is_flat(picture: &[u8], width: usize, (x, y): (usize, usize)) -> bool {
    let at = |x: usize, y: usize| (y * width + x) * 4;
    let (left, right) = (x - REACH, x + REACH);
    let (up, down) = (y - REACH, y + REACH);
    [
        (left, y),
        (right, y),
        (x, up),
        (x, down),
        (left, up),
        (right, down),
    ]
    .iter()
    .all(|&(a, b)| (0..3).all(|c| picture[at(a, b) + c].abs_diff(picture[at(x, y) + c]) <= 1))
}

fn compare(ours: &[u8], theirs: &[u8], size: (u32, u32)) -> Likeness {
    assert_eq!(ours.len(), theirs.len(), "the pictures differ in size");
    let (width, height) = (size.0 as usize, size.1 as usize);
    let total: u64 = ours
        .chunks(4)
        .zip(theirs.chunks(4))
        .flat_map(|(a, b)| (0..3).map(|c| u64::from(a[c].abs_diff(b[c]))))
        .sum();
    let (mut flat, mut within) = (0usize, 0usize);
    for y in REACH..height - REACH {
        for x in REACH..width - REACH {
            if is_flat(theirs, width, (x, y)) {
                flat += 1;
                within += usize::from(worst(ours, theirs, (y * width + x) * 4) <= TOLERANCE);
            }
        }
    }
    let pixels = (width * height) as f64;
    Likeness {
        flat: flat as f64 / pixels,
        flat_within: within as f64 / flat.max(1) as f64,
        mean: total as f64 / (pixels * 3.0),
    }
}

/// Draws the first frame of a clip at its own size and compares it.
fn likeness_to_ffmpeg(painter: &mut VideoPainter, gpu: &Arc<Gpu>, clip: &str) -> Likeness {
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
    let ours = read_back(gpu, &drawn, size);
    let likeness = compare(&ours, &reference(&path, color), size);
    eprintln!(
        "{clip}: {color:?}, flat {:.1} % of the picture with {:.3} % within ±{TOLERANCE}, mean difference {:.3}",
        likeness.flat * 100.0,
        likeness.flat_within * 100.0,
        likeness.mean
    );
    likeness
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
        .filter(|clip| {
            let likeness = likeness_to_ffmpeg(&mut painter, &gpu, clip);
            likeness.flat_within < WANTED_FLAT || likeness.mean >= MAX_MEAN
        })
        .collect();
    assert!(failed.is_empty(), "off in {failed:?}");
}
