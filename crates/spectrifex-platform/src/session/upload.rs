//! Puts a software decoded frame into an NV12 texture: written into one the
//! processor can map, then copied by the GPU into one the video processor
//! takes. Those are reused: one goes back to the pool only when its frame is
//! dropped, so a frame still waiting to be shown is never written over.

use std::sync::{Arc, Mutex};

use spectrifex_ffmpeg_sys as ff;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Texture2D, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_WRITE, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_WRITE_DISCARD, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};

use super::nv12::{self, Chroma, Plane, Size, Target};
use crate::ffmpeg::{text, Frame};
use crate::gpu::Gpu;

type Free = Arc<Mutex<Vec<ID3D11Texture2D>>>;

/// A texture on loan from the pool.
pub struct PooledTexture {
    texture: ID3D11Texture2D,
    pool: Free,
}

impl PooledTexture {
    pub fn texture(&self) -> &ID3D11Texture2D {
        &self.texture
    }
}

impl Drop for PooledTexture {
    fn drop(&mut self) {
        let mut free = self.pool.lock().unwrap_or_else(|e| e.into_inner());
        free.push(self.texture.clone());
    }
}

/// The textures of one video size.
#[derive(Default)]
pub struct Uploader {
    free: Free,
    /// Where each frame is written: the processor cannot map what the video
    /// processor reads.
    staging: Option<ID3D11Texture2D>,
    /// The even size of the textures.
    size: (u32, u32),
}

impl Uploader {
    pub fn upload(&mut self, gpu: &Gpu, frame: &Frame) -> Result<PooledTexture, String> {
        // SAFETY: a decoded frame we own.
        let raw = unsafe { &*frame.as_ptr() };
        let size = Size {
            width: usize::try_from(raw.width).map_err(|_| "fotograma sin ancho")?,
            height: usize::try_from(raw.height).map_err(|_| "fotograma sin alto")?,
        };
        // NV12 needs an even size.
        let even = |v: usize| v.next_multiple_of(2) as u32;
        let allocated = (even(size.width), even(size.height));
        let texture = self.texture(gpu, allocated)?;
        let staging = match &self.staging {
            Some(staging) => staging.clone(),
            None => {
                let staging = nv12_texture(gpu, allocated, Use::Write)?;
                self.staging.insert(staging).clone()
            }
        };
        let loan = PooledTexture {
            texture,
            pool: Arc::clone(&self.free),
        };
        // SAFETY: the planes of this frame, read while it lives.
        let (luma, chroma) = unsafe { planes(raw, size)? };
        write_texture(gpu, &staging, allocated, size, luma, &chroma)?;
        // SAFETY: two textures of one size and format on the same device.
        unsafe { gpu.context.CopyResource(&loan.texture, &staging) };
        Ok(loan)
    }

    /// A free texture of `size` for a frame to stay in.
    fn texture(&mut self, gpu: &Gpu, size: (u32, u32)) -> Result<ID3D11Texture2D, String> {
        if size != self.size {
            // Loans of the old size go back to the old pool and die with it.
            self.free = Free::default();
            self.staging = None;
            self.size = size;
        }
        if let Some(texture) = self.free.lock().unwrap_or_else(|e| e.into_inner()).pop() {
            return Ok(texture);
        }
        nv12_texture(gpu, size, Use::Show)
    }
}

#[derive(Clone, Copy)]
enum Use {
    /// Mapped by the processor, copied from by the GPU.
    Write,
    /// Read by the video processor.
    Show,
}

fn nv12_texture(gpu: &Gpu, size: (u32, u32), purpose: Use) -> Result<ID3D11Texture2D, String> {
    let (usage, bind, access) = match purpose {
        Use::Write => (
            D3D11_USAGE_DYNAMIC,
            D3D11_BIND_SHADER_RESOURCE.0 as u32,
            D3D11_CPU_ACCESS_WRITE.0 as u32,
        ),
        Use::Show => (D3D11_USAGE_DEFAULT, 0, 0),
    };
    let desc = D3D11_TEXTURE2D_DESC {
        Width: size.0,
        Height: size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: usage,
        BindFlags: bind,
        CPUAccessFlags: access,
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: a complete descriptor and an out pointer.
    unsafe { gpu.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(|e| format!("no se pudo crear una textura NV12: {e}"))?;
    texture.ok_or_else(|| "sin textura".into())
}

/// The planes of a frame in a format that can be uploaded.
///
/// # Safety
/// `frame` is a decoded software frame of `size` that outlives the planes.
unsafe fn planes<'a>(
    frame: &'a ff::AVFrame,
    size: Size,
) -> Result<(Plane<'a>, Chroma<'a>), String> {
    let plane = |index: usize, rows: usize, length: usize| -> Result<Plane<'a>, String> {
        let stride = usize::try_from(frame.linesize[index])
            .ok()
            .filter(|&s| s >= length && !frame.data[index].is_null())
            .ok_or("el fotograma está mal formado")?;
        // SAFETY: the decoder gives `rows` rows `stride` apart; the last one
        // holds at least `length` bytes.
        let bytes =
            unsafe { std::slice::from_raw_parts(frame.data[index], stride * (rows - 1) + length) };
        Ok(Plane { bytes, stride })
    };
    if size.width == 0 || size.height == 0 {
        return Err("el fotograma está vacío".into());
    }
    let luma = plane(0, size.height, size.width)?;
    let (rows, width) = (size.chroma_height(), size.chroma_width());
    let chroma = match frame.format {
        ff::AVPixelFormat_AV_PIX_FMT_YUV420P | ff::AVPixelFormat_AV_PIX_FMT_YUVJ420P => {
            Chroma::Planar(plane(1, rows, width)?, plane(2, rows, width)?)
        }
        ff::AVPixelFormat_AV_PIX_FMT_NV12 => Chroma::Interleaved(plane(1, rows, width * 2)?),
        other => {
            // SAFETY: returns a static string or null.
            let name = text(unsafe { ff::av_get_pix_fmt_name(other) });
            return Err(format!("formato de píxel {name} sin soporte"));
        }
    };
    Ok((luma, chroma))
}

fn write_texture(
    gpu: &Gpu,
    texture: &ID3D11Texture2D,
    allocated: (u32, u32),
    size: Size,
    luma: Plane<'_>,
    chroma: &Chroma<'_>,
) -> Result<(), String> {
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: a dynamic texture mapped for writing only; nothing is read back.
    unsafe {
        gpu.context
            .Map(texture, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
    }
    .map_err(|e| format!("no se pudo escribir la textura: {e}"))?;
    let pitch = mapped.RowPitch as usize;
    let luma_rows = allocated.1 as usize;
    // SAFETY: a mapped NV12 texture holds its luma rows and half as many chroma
    // rows, all `RowPitch` apart, writable until Unmap.
    let bytes = unsafe {
        std::slice::from_raw_parts_mut(mapped.pData.cast::<u8>(), pitch * (luma_rows * 3 / 2))
    };
    let mut target = Target {
        bytes,
        pitch,
        luma_rows,
    };
    let written = nv12::write(&mut target, size, luma, chroma);
    // SAFETY: mapped above.
    unsafe { gpu.context.Unmap(texture, 0) };
    written
        .then_some(())
        .ok_or_else(|| "el fotograma no cabe en su textura".into())
}
