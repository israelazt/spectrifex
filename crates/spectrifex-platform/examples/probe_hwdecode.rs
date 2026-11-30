//! Probe: decodes the video of a file as fast as it can, with D3D11VA on a device
//! of our own, and says which path it took, how fast and at what CPU cost.
//! Nothing is drawn and no frame is copied to the CPU.
//!
//! `cargo build --release -p spectrifex-platform --example probe_hwdecode`, then
//! `powershell -File tools/run_with_ffmpeg.ps1 target/release/examples/probe_hwdecode.exe
//! <file> [--frames 2000]`

#[cfg(windows)]
mod common;
#[cfg(windows)]
#[path = "common/decode.rs"]
mod decode;

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (path, frames) = match args.as_slice() {
        [path] => (path, Ok(2000)),
        [path, flag, count] if flag == "--frames" => (path, count.parse::<u32>()),
        _ => (&String::new(), Ok(0)),
    };
    let (false, Ok(frames)) = (path.is_empty(), frames) else {
        eprintln!("usage: probe_hwdecode <file> [--frames N]");
        std::process::exit(2);
    };
    if let Err(error) = probe::run(path, frames) {
        eprintln!("{path}: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod probe {
    use std::time::{Duration, Instant};

    use spectrifex_ffmpeg_sys as ff;
    use windows::core::Interface;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::Graphics::Direct3D11::{ID3D11Texture2D, D3D11_TEXTURE2D_DESC};
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_FORMAT_P010};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    use crate::decode::{create_device, Decoder};

    pub fn run(path: &str, wanted: u32) -> Result<(), String> {
        let (device, _context) = create_device()?;
        let mut decoder = Decoder::open(path, &device)?;
        let (cpu_before, started) = (cpu_time()?, Instant::now());
        let mut frames = 0;
        let mut kind = String::new();
        while frames < wanted {
            let Some(frame) = decoder.next_frame()? else {
                break;
            };
            if frames == 0 {
                // SAFETY: the frame is valid until the next call of the decoder.
                kind = unsafe { describe(&*frame) }?;
            }
            frames += 1;
        }
        let wall = started.elapsed().as_secs_f64();
        let cpu = (cpu_time()? - cpu_before).as_secs_f64();
        if frames == 0 {
            return Err("no frame was decoded".into());
        }
        let name = std::path::Path::new(path)
            .file_name()
            .map_or_else(|| path.into(), |n| n.to_string_lossy());
        println!(
            "{name} | {kind} | decoder {} | frames {frames} | {:.0} fps | CPU {:.0} % of one core",
            decoder.name,
            f64::from(frames) / wall,
            100.0 * cpu / wall
        );
        Ok(())
    }

    /// The format of a frame and whether it is in the GPU.
    ///
    /// # Safety
    /// `frame` must be a frame just received from a decoder.
    unsafe fn describe(frame: &ff::AVFrame) -> Result<String, String> {
        if frame.format != ff::AVPixelFormat_AV_PIX_FMT_D3D11 {
            let format = match frame.format {
                ff::AVPixelFormat_AV_PIX_FMT_YUV420P => "YUV420P".to_string(),
                ff::AVPixelFormat_AV_PIX_FMT_YUV420P10LE => "YUV420P10".to_string(),
                ff::AVPixelFormat_AV_PIX_FMT_NV12 => "NV12".to_string(),
                other => format!("AVPixelFormat {other}"),
            };
            return Ok(format!("{format} | sw"));
        }
        // SAFETY: with AV_PIX_FMT_D3D11, data[0] is the ID3D11Texture2D (borrowed from
        // the frame) and data[1] the index of the slice of the array.
        let raw = frame.data[0].cast();
        let texture = unsafe { ID3D11Texture2D::from_raw_borrowed(&raw) }
            .ok_or("the D3D11 frame has no texture")?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: a live texture and a descriptor to fill.
        unsafe { texture.GetDesc(&mut desc) };
        let format = match desc.Format {
            DXGI_FORMAT_NV12 => "NV12".to_string(),
            DXGI_FORMAT_P010 => "P010".to_string(),
            other => format!("DXGI_FORMAT {}", other.0),
        };
        Ok(format!(
            "{format} {}x{} array of {} (first slice {}) | hw",
            desc.Width, desc.Height, desc.ArraySize, frame.data[1] as usize
        ))
    }

    /// CPU time (kernel and user) this process has used.
    fn cpu_time() -> Result<Duration, String> {
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        // SAFETY: four FILETIMEs to fill for the current process (a pseudo handle).
        unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) }
            .map_err(|e| format!("GetProcessTimes failed: {e}"))?;
        // A FILETIME counts 100 ns.
        let ticks = |t: &FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        Ok(Duration::from_nanos((ticks(kernel) + ticks(user)) * 100))
    }
}
