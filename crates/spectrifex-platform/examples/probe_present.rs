//! Probe: plays the video of a file in a window with the video processor and a flip
//! model swapchain, without sound, and says what the system offers: P010 in the
//! processor, overlay planes and the composition swapchain.
//!
//! With `--caps` it only asks and opens no window.
//!
//! `cargo build --release -p spectrifex-platform --example probe_present`, then
//! `powershell -File tools/run_with_ffmpeg.ps1 target/release/examples/probe_present.exe
//! <file> [--caps]`

#[cfg(windows)]
#[path = "common/capabilities.rs"]
mod capabilities;
#[cfg(windows)]
mod common;
#[cfg(windows)]
#[path = "common/decode.rs"]
mod decode;
#[cfg(windows)]
#[path = "common/present.rs"]
mod present;

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (path, caps_only) = match args.as_slice() {
        [path] => (path, false),
        [path, flag] if flag == "--caps" => (path, true),
        _ => {
            eprintln!("usage: probe_present <file> [--caps]");
            std::process::exit(2);
        }
    };
    if let Err(error) = probe::run(path, caps_only) {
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
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Direct3D11::{
        ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    };
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::{Window, WindowId};

    use crate::capabilities;
    use crate::common::{check, Input};
    use crate::decode::{create_device, Decoder};
    use crate::present::{Processor, Screen, Size};

    /// A reference of our own to a decoded frame: the one on screen stays alive until
    /// the next one has been presented, so the decoder cannot reuse its surface.
    struct Held(*mut ff::AVFrame);

    impl Drop for Held {
        fn drop(&mut self) {
            // SAFETY: allocated by us and freed once.
            unsafe { ff::av_frame_free(&mut self.0) };
        }
    }

    impl Held {
        fn of(frame: *const ff::AVFrame) -> Result<Self, String> {
            // SAFETY: a plain allocation; null is checked.
            let held = Self(unsafe { ff::av_frame_alloc() });
            if held.0.is_null() {
                return Err("av_frame_alloc failed".into());
            }
            // SAFETY: `frame` is the decoder's current frame.
            check(unsafe { ff::av_frame_ref(held.0, frame) }, "av_frame_ref")?;
            Ok(held)
        }

        fn size(&self) -> Size {
            // SAFETY: a referenced frame.
            let frame = unsafe { &*self.0 };
            Size {
                width: frame.width.unsigned_abs(),
                height: frame.height.unsigned_abs(),
            }
        }

        /// The decoder's texture and the slice of this frame.
        fn surface(&self) -> Result<(ID3D11Texture2D, u32), String> {
            // SAFETY: a referenced frame.
            let frame = unsafe { &*self.0 };
            if frame.format != ff::AVPixelFormat_AV_PIX_FMT_D3D11 {
                return Err("this probe only shows frames decoded in the GPU".into());
            }
            let raw = frame.data[0].cast();
            // SAFETY: with AV_PIX_FMT_D3D11, data[0] is the texture, borrowed here.
            let texture = unsafe { ID3D11Texture2D::from_raw_borrowed(&raw) }
                .ok_or("the D3D11 frame has no texture")?;
            Ok((texture.clone(), frame.data[1] as usize as u32))
        }
    }

    pub fn run(path: &str, caps_only: bool) -> Result<(), String> {
        let (device, context) = create_device()?;
        let mut decoder = Decoder::open(path, &device)?;
        println!("decoder {}", decoder.name);
        let first = decoder.next_frame()?.ok_or("no frame was decoded")?;
        let first = Held::of(first)?;
        if caps_only {
            let video = first.size();
            let processor = Processor::new(&device, &context, video, video)?;
            capabilities::report(&device, &processor.enumerator);
            return Ok(());
        }
        let mut app = App {
            period: frame_period(path)?,
            device,
            context,
            decoder,
            pending: Some(first),
            view: None,
            on_screen: None,
            next: Instant::now(),
            shown: 0,
            error: None,
        };
        let events = EventLoop::new().map_err(|e| format!("no event loop: {e}"))?;
        events
            .run_app(&mut app)
            .map_err(|e| format!("the event loop failed: {e}"))?;
        println!("presented {} frames", app.shown);
        app.error.map_or(Ok(()), Err)
    }

    /// The time between frames, from the average rate of the video stream.
    fn frame_period(path: &str) -> Result<Duration, String> {
        let input = Input::open(path)?;
        let rate = input
            .streams()
            .iter()
            // SAFETY: streams of the open file with their parameters.
            .map(|&s| unsafe { &*s })
            .find(|s| unsafe { (*s.codecpar).codec_type } == ff::AVMediaType_AVMEDIA_TYPE_VIDEO)
            .map(|s| s.avg_frame_rate)
            .filter(|r| r.num > 0 && r.den > 0)
            .ok_or("the video has no frame rate")?;
        Ok(Duration::from_secs_f64(
            f64::from(rate.den) / f64::from(rate.num),
        ))
    }

    /// The window and what draws on it. Fields drop in this order.
    struct View {
        screen: Screen,
        processor: Processor,
        window: Window,
    }

    struct App {
        view: Option<View>,
        pending: Option<Held>,
        on_screen: Option<Held>,
        decoder: Decoder,
        context: ID3D11DeviceContext,
        device: ID3D11Device,
        period: Duration,
        next: Instant,
        shown: u32,
        error: Option<String>,
    }

    impl App {
        fn open_window(&self, events: &ActiveEventLoop) -> Result<View, String> {
            let attributes = Window::default_attributes()
                .with_title("Spectrifex · probe_present")
                .with_inner_size(LogicalSize::new(1280.0, 720.0));
            let window = events
                .create_window(attributes)
                .map_err(|e| format!("no window: {e}"))?;
            let handle = window
                .window_handle()
                .map_err(|e| format!("no window handle: {e}"))?;
            let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                return Err("not a Win32 window".into());
            };
            let hwnd = HWND(handle.hwnd.get() as *mut std::ffi::c_void);
            let inner = window.inner_size();
            let size = Size {
                width: inner.width,
                height: inner.height,
            };
            let video = self.pending.as_ref().ok_or("no first frame")?.size();
            let processor = Processor::new(&self.device, &self.context, video, size)?;
            let screen = Screen::new(&self.device, hwnd, size)?;
            Ok(View {
                screen,
                processor,
                window,
            })
        }

        /// Shows the pending frame and decodes the next. `false` at the end.
        fn step(&mut self) -> Result<bool, String> {
            let (Some(view), Some(frame)) = (self.view.as_mut(), self.pending.take()) else {
                return Ok(false);
            };
            let (texture, slice) = frame.surface()?;
            view.screen
                .show(&mut view.processor, &texture, slice, frame.size())?;
            self.shown += 1;
            if self.shown == 1 {
                // Asked again with a swapchain on screen: overlay answers can depend on it.
                capabilities::report(&self.device, &view.processor.enumerator);
            }
            // The previous frame is released only now that this one is presented.
            self.on_screen = Some(frame);
            self.pending = match self.decoder.next_frame()? {
                Some(next) => Some(Held::of(next)?),
                None => None,
            };
            Ok(self.pending.is_some())
        }

        fn stop(&mut self, events: &ActiveEventLoop, result: Result<(), String>) {
            self.error = result.err();
            events.exit();
        }
    }

    impl ApplicationHandler for App {
        fn resumed(&mut self, events: &ActiveEventLoop) {
            if self.view.is_some() {
                return;
            }
            match self.open_window(events) {
                Ok(view) => self.view = Some(view),
                Err(error) => self.stop(events, Err(error)),
            }
        }

        fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            match event {
                WindowEvent::CloseRequested => events.exit(),
                WindowEvent::Resized(inner) if inner.width > 0 && inner.height > 0 => {
                    let size = Size {
                        width: inner.width,
                        height: inner.height,
                    };
                    if let Some(view) = self.view.as_mut() {
                        if let Err(error) = view.screen.resize(size) {
                            self.stop(events, Err(error));
                        }
                    }
                }
                _ => {}
            }
        }

        fn about_to_wait(&mut self, events: &ActiveEventLoop) {
            if self.view.is_none() || events.exiting() {
                return;
            }
            if Instant::now() >= self.next {
                // A minimized window has nothing to draw on.
                let minimized = self
                    .view
                    .as_ref()
                    .is_some_and(|v| v.window.is_minimized() == Some(true));
                if !minimized {
                    match self.step() {
                        Ok(true) => {}
                        Ok(false) => return self.stop(events, Ok(())),
                        Err(error) => return self.stop(events, Err(error)),
                    }
                }
                self.next += self.period;
                // Never try to catch up after a stall.
                self.next = self.next.max(Instant::now());
            }
            events.set_control_flow(ControlFlow::WaitUntil(self.next));
        }
    }
}
