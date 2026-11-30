//! The default output device through WASAPI in shared mode, woken by events,
//! with a 100 ms buffer so it wakes the program as little as it can.

use spectrifex_domain::log_warn;
use windows::core::w;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioClient, IAudioClock, IAudioRenderClient, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
};

use crate::win::Event;

/// 100 ms in units of 100 ns.
const BUFFER_DURATION: i64 = 1_000_000;

/// COM for the thread that holds this, until it is dropped. Drop it after every
/// COM object of the thread.
pub struct ComThread(bool);

impl ComThread {
    pub fn enter() -> Self {
        // SAFETY: balanced by the Drop below when it succeeds.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self(result.is_ok())
    }
}

impl Drop for ComThread {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: this thread's successful CoInitializeEx.
            unsafe { CoUninitialize() };
        }
    }
}

/// The thread is scheduled as one that plays media while this lives.
pub struct ProAudioThread(Option<HANDLE>);

impl ProAudioThread {
    pub fn enter() -> Self {
        let mut index = 0;
        // SAFETY: a static task name and a place for the index.
        let handle = unsafe { AvSetMmThreadCharacteristicsW(w!("Playback"), &mut index) };
        if let Err(error) = &handle {
            log_warn!("the audio thread keeps its normal priority: {error}");
        }
        Self(handle.ok())
    }
}

impl Drop for ProAudioThread {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            // SAFETY: the handle this thread got above.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

/// What the device wants to be given: interleaved 32 bit floats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MixFormat {
    pub rate: u32,
    pub channels: u16,
    /// Which speaker each channel is, as Windows numbers them; 0 if unknown.
    pub speakers: u32,
}

/// An open output stream on the default device.
pub struct AudioDevice {
    client: IAudioClient,
    render: IAudioRenderClient,
    clock: IAudioClock,
    volume: ISimpleAudioVolume,
    /// Set by the device when it wants more.
    pub wanted: Event,
    pub format: MixFormat,
    buffer_frames: u32,
    /// Units of the device position in a second.
    frequency: u64,
}

fn failed(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |error| format!("audio, {what}: {error}")
}

impl AudioDevice {
    pub fn open() -> Result<Self, String> {
        // SAFETY: COM is initialized on this thread by the caller.
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(failed("sin enumerador"))?;
        // SAFETY: a live enumerator.
        let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
            .map_err(failed("sin dispositivo de salida"))?;
        // SAFETY: a live device; no activation parameters.
        let client: IAudioClient =
            unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(failed("no se pudo activar"))?;
        let format = initialize(&client)?;
        let wanted = Event::new()?;
        // SAFETY: the stream was initialized to be driven by events, and the
        // event outlives the client (field order does not matter: both are
        // dropped with the device).
        unsafe { client.SetEventHandle(wanted.handle()) }.map_err(failed("sin evento"))?;
        // SAFETY: services of an initialized client.
        unsafe {
            let render: IAudioRenderClient = client.GetService().map_err(failed("sin salida"))?;
            let clock: IAudioClock = client.GetService().map_err(failed("sin reloj"))?;
            let volume: ISimpleAudioVolume = client.GetService().map_err(failed("sin volumen"))?;
            let buffer_frames = client.GetBufferSize().map_err(failed("sin búfer"))?;
            let frequency = clock.GetFrequency().map_err(failed("sin frecuencia"))?;
            Ok(Self {
                client,
                render,
                clock,
                volume,
                wanted,
                format,
                buffer_frames,
                frequency: frequency.max(1),
            })
        }
    }

    /// Frames written and not yet played.
    pub fn padding(&self) -> Result<u32, String> {
        // SAFETY: an initialized client.
        unsafe { self.client.GetCurrentPadding() }.map_err(failed("relleno"))
    }

    pub fn free_frames(&self) -> Result<usize, String> {
        Ok(self.buffer_frames.saturating_sub(self.padding()?) as usize)
    }

    /// Writes `frames` frames, which the caller knows to fit, letting `fill`
    /// put the samples in the device's buffer.
    pub fn write(&self, frames: usize, fill: impl FnOnce(&mut [f32])) -> Result<(), String> {
        let count = u32::try_from(frames).map_err(|_| "audio: demasiado".to_string())?;
        if count == 0 {
            return Ok(());
        }
        // SAFETY: the device gives a buffer of `count` frames of its mix format,
        // floats, aligned and writable until ReleaseBuffer.
        unsafe {
            let buffer = self.render.GetBuffer(count).map_err(failed("búfer"))?;
            let samples = std::slice::from_raw_parts_mut(
                buffer.cast::<f32>(),
                frames * usize::from(self.format.channels),
            );
            fill(samples);
            self.render
                .ReleaseBuffer(count, 0)
                .map_err(failed("entrega"))
        }
    }

    /// The frames the device has played since it was last reset.
    pub fn played_frames(&self) -> Result<u64, String> {
        let mut position = 0;
        // SAFETY: a live clock and a place for the position.
        unsafe { self.clock.GetPosition(&mut position, None) }.map_err(failed("posición"))?;
        let frames =
            u128::from(position) * u128::from(self.format.rate) / u128::from(self.frequency);
        Ok(u64::try_from(frames).unwrap_or(u64::MAX))
    }

    pub fn start(&self) -> Result<(), String> {
        // SAFETY: an initialized, stopped client.
        unsafe { self.client.Start() }.map_err(failed("arrancar"))
    }

    pub fn stop(&self) -> Result<(), String> {
        // SAFETY: an initialized client.
        unsafe { self.client.Stop() }.map_err(failed("parar"))
    }

    /// Throws away what is queued and sets the position back to zero. The
    /// stream must be stopped.
    pub fn reset(&self) -> Result<(), String> {
        // SAFETY: an initialized, stopped client.
        unsafe { self.client.Reset() }.map_err(failed("vaciar"))
    }

    /// The volume of this program in the mixer: the samples are never touched.
    pub fn set_volume(&self, gain: f32, muted: bool) -> Result<(), String> {
        // SAFETY: a live volume interface; no event context.
        unsafe {
            self.volume
                .SetMasterVolume(gain.clamp(0.0, 1.0), std::ptr::null())
                .map_err(failed("volumen"))?;
            self.volume
                .SetMute(muted, std::ptr::null())
                .map_err(failed("silencio"))
        }
    }
}

/// Starts a shared stream in the device's own format.
fn initialize(client: &IAudioClient) -> Result<MixFormat, String> {
    // SAFETY: a live client; the format it returns is ours to free.
    let mix = unsafe { client.GetMixFormat() }.map_err(failed("formato"))?;
    // SAFETY: a valid format until it is freed below.
    let format = unsafe { read_format(mix) };
    let started = format.and_then(|format| {
        // SAFETY: the format the client itself gave.
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                BUFFER_DURATION,
                0,
                mix,
                None,
            )
        }
        .map(|()| format)
        .map_err(failed("iniciar"))
    });
    // SAFETY: allocated by GetMixFormat, freed once and not used after.
    unsafe { CoTaskMemFree(Some(mix as *const _)) };
    started
}

/// # Safety
/// `mix` points to a format of the size its own `cbSize` says.
unsafe fn read_format(mix: *const WAVEFORMATEX) -> Result<MixFormat, String> {
    // SAFETY: the caller's contract. The structure is packed: read by value.
    let base = unsafe { std::ptr::read_unaligned(mix) };
    let tag = u32::from(base.wFormatTag);
    let (float, speakers) = if tag == WAVE_FORMAT_EXTENSIBLE && base.cbSize >= 22 {
        // SAFETY: an extensible format is this long.
        let long = unsafe { std::ptr::read_unaligned(mix.cast::<WAVEFORMATEXTENSIBLE>()) };
        let kind = long.SubFormat;
        (kind == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, long.dwChannelMask)
    } else {
        (tag == WAVE_FORMAT_IEEE_FLOAT, 0)
    };
    let (rate, channels, bits) = (base.nSamplesPerSec, base.nChannels, base.wBitsPerSample);
    if !float || bits != 32 || channels == 0 || rate == 0 {
        return Err(format!(
            "audio: formato de mezcla sin soporte ({bits} bits, {channels} canales, {rate} Hz)"
        ));
    }
    Ok(MixFormat {
        rate,
        channels,
        speakers,
    })
}
