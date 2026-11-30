//! Decodes the video of a file as fast as it can and measures it: what the
//! player costs before anything is painted.

use std::path::Path;
use std::time::Instant;

use spectrifex_domain::decode_report::DecodeReport;
use spectrifex_domain::media::{DecodePath, MediaTime};
use spectrifex_domain::ports::DecodeBencher;
use spectrifex_domain::texts;
use spectrifex_ffmpeg_sys as ff;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

use super::decoder::{is_hardware, Received, VideoDecoder};
use super::open::{FfmpegOpener, Opened};
use super::upload::Uploader;
use crate::ffmpeg::{FormatCtx, Frame, Packet};
use crate::gpu::Gpu;

impl DecodeBencher for FfmpegOpener {
    fn decode_bench(
        &self,
        path: &Path,
        frames: u32,
        software: bool,
    ) -> Result<DecodeReport, String> {
        let gpu = self.gpu()?;
        let opened = Opened::new(path)?;
        let stream = opened.played.video.ok_or(texts::NO_VIDEO)?;
        let (parameters, _) = opened.stream(stream)?;
        let mut bench = Bench {
            decoder: VideoDecoder::open(&parameters, &gpu, software)?,
            gpu: &gpu,
            uploader: Uploader::default(),
            decoded: 0,
            wanted: frames,
            path: None,
        };
        let cpu_before = cpu_time()?;
        let started = Instant::now();
        bench.run(&opened.input, stream)?;
        let elapsed = started.elapsed();
        let cpu = cpu_time()? - cpu_before;
        Ok(DecodeReport {
            decoder: bench.decoder.name().to_string(),
            path: bench.path.ok_or("no se decodificó ningún fotograma")?,
            frames: bench.decoded,
            elapsed: MediaTime::from_secs_f64(elapsed.as_secs_f64()),
            cpu,
        })
    }
}

struct Bench<'a> {
    decoder: VideoDecoder,
    gpu: &'a Gpu,
    uploader: Uploader,
    decoded: u32,
    wanted: u32,
    path: Option<DecodePath>,
}

impl Bench<'_> {
    fn run(&mut self, input: &FormatCtx, stream: usize) -> Result<(), String> {
        let packet = Packet::new()?;
        while self.decoded < self.wanted {
            // SAFETY: our open file and our packet.
            let read = unsafe { ff::av_read_frame(input.as_ptr(), packet.as_ptr()) };
            if read < 0 {
                // The end: take out what the decoder still holds.
                self.decoder.send(None)?;
                return self.drain();
            }
            // SAFETY: the packet was just filled.
            let ours = unsafe { (*packet.as_ptr()).stream_index } as usize == stream;
            if ours {
                self.decoder.send(Some(&packet))?;
                self.drain()?;
            }
            // SAFETY: our packet, sent or not wanted.
            unsafe { ff::av_packet_unref(packet.as_ptr()) };
        }
        Ok(())
    }

    fn drain(&mut self) -> Result<(), String> {
        while self.decoded < self.wanted {
            let Received::Frame(frame) = self.decoder.receive()? else {
                break;
            };
            self.count(&frame)?;
        }
        Ok(())
    }

    /// A frame in memory costs its upload too, as when it is played.
    fn count(&mut self, frame: &Frame) -> Result<(), String> {
        self.path.get_or_insert_with(|| self.decoder.path_of(frame));
        if !is_hardware(frame) {
            self.uploader.upload(self.gpu, frame)?;
        }
        self.decoded += 1;
        Ok(())
    }
}

/// The processor time of this process, in all its threads.
fn cpu_time() -> Result<MediaTime, String> {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the pseudo handle of this process and four places to write.
    unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) }
        .map_err(|e| format!("GetProcessTimes: {e}"))?;
    let ticks = |t: &FILETIME| i64::from(t.dwHighDateTime) << 32 | i64::from(t.dwLowDateTime);
    // A tick is 100 ns.
    Ok(MediaTime::from_micros((ticks(kernel) + ticks(user)) / 10))
}
