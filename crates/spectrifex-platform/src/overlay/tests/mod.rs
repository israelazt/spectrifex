//! The overlay on a real graphics card, drawn on a texture and read back to
//! look at its pixels. Reading a texture back is something only these tests do.
//! They need the card, so they are `#[ignore]`: `cargo test -p
//! spectrifex-platform overlay -- --ignored`.

mod design;
mod pictures;
mod png;

use std::sync::Arc;

use spectrifex_domain::draw::{Align, Draw, DrawList, Font, Rgba, Stop};
use spectrifex_domain::layout::Rect;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

use super::Overlay;
use crate::gpu::{Gpu, Target};

pub const ICONS: &[u8] = include_bytes!("../../../../spectrifex-ui/assets/fonts/lucide.ttf");

/// A texture like the window's back buffer, and what is behind the overlay.
pub struct Screen {
    pub gpu: Arc<Gpu>,
    pub target: Target,
    texture: ID3D11Texture2D,
}

/// BGRA, a row after another with no padding.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Pixels {
    pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y * self.width + x) as usize * 4;
        [
            self.bgra[i],
            self.bgra[i + 1],
            self.bgra[i + 2],
            self.bgra[i + 3],
        ]
    }
}

impl Screen {
    pub fn new(size: (u32, u32)) -> Self {
        Self::on(Arc::new(Gpu::new().expect("a graphics card")), size)
    }

    /// Another of a different size on the same card: what is drawn for one
    /// works for the other.
    pub fn another(&self, size: (u32, u32)) -> Self {
        Self::on(Arc::clone(&self.gpu), size)
    }

    fn on(gpu: Arc<Gpu>, size: (u32, u32)) -> Self {
        let description = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let mut texture = None;
        // SAFETY: the description and the output live through the call.
        unsafe {
            gpu.device
                .CreateTexture2D(&description, None, Some(&mut texture))
        }
        .expect("a texture");
        let texture = texture.expect("a texture");
        let target = Target::new(texture.clone(), size);
        Self {
            gpu,
            target,
            texture,
        }
    }

    /// Fills it with one colour, as what the video would be.
    pub fn fill(&self, color: [f32; 4]) {
        let mut view = None;
        // SAFETY: a render target of this device and a live output.
        unsafe {
            self.gpu
                .device
                .CreateRenderTargetView(&self.texture, None, Some(&mut view))
        }
        .expect("a view");
        // SAFETY: the view just made, and a colour that lives through it.
        unsafe {
            self.gpu
                .context
                .ClearRenderTargetView(&view.expect("a view"), &color)
        };
    }

    pub fn overlay(&self) -> Overlay {
        Overlay::new(Arc::clone(&self.gpu), ICONS).expect("an overlay")
    }

    pub fn read(&self) -> Pixels {
        let (width, height) = self.target.size;
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut staging = None;
        let context = &self.gpu.context;
        // SAFETY: the description and the output live through the call.
        unsafe {
            self.gpu
                .device
                .CreateTexture2D(&description, None, Some(&mut staging))
        }
        .expect("a staging texture");
        let staging: ID3D11Texture2D = staging.expect("a staging texture");
        // SAFETY: two textures of this device, of the same size and format.
        unsafe { context.CopyResource(&staging, &self.texture) };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: a staging texture mapped for reading; `mapped` lives through it.
        unsafe { context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }.expect("map");
        let mut bgra = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height as usize {
            // SAFETY: each row has `width` pixels of four bytes, `RowPitch`
            // apart, in memory that stays mapped until the `Unmap` below.
            let line = unsafe {
                std::slice::from_raw_parts(
                    mapped
                        .pData
                        .cast::<u8>()
                        .add(row * mapped.RowPitch as usize),
                    width as usize * 4,
                )
            };
            bgra.extend_from_slice(line);
        }
        // SAFETY: mapped above.
        unsafe { context.Unmap(&staging, 0) };
        Pixels {
            width,
            height,
            bgra,
        }
    }
}

pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba {
    Rgba { r, g, b, a }
}

pub fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// A list with one of everything, as a small card.
pub fn sample() -> DrawList {
    let mut list = vec![Draw::RoundedRect {
        area: rect(20, 20, 300, 100),
        radius: 14.0,
        color: rgba(28, 29, 29, 235),
    }];
    list.extend(sample_bar());
    list.extend(sample_controls());
    list
}

fn sample_bar() -> [Draw; 2] {
    let stop = |at, r, g, b| Stop {
        at,
        color: rgba(r, g, b, 255),
    };
    [
        Draw::Glow {
            area: rect(40, 40, 120, 8),
            radius: 4.0,
            spread: 6.0,
            color: rgba(0, 242, 170, 90),
        },
        Draw::Gradient {
            area: rect(40, 40, 120, 8),
            radius: 4.0,
            stops: vec![
                stop(0.0, 7, 243, 172),
                stop(0.5, 187, 254, 223),
                stop(1.0, 80, 240, 247),
            ],
        },
    ]
}

fn sample_controls() -> [Draw; 4] {
    [
        Draw::Circle {
            area: rect(150, 70, 44, 44),
            color: rgba(0, 242, 170, 255),
        },
        Draw::Icon {
            area: rect(150, 70, 44, 44),
            glyph: '\u{e13c}',
            size: 24.0,
            color: rgba(0, 0, 0, 255),
        },
        Draw::Text {
            area: rect(40, 70, 100, 30),
            align: Align::Left,
            text: "00:12:45".into(),
            font: Font::MonoBold,
            size: 15.0,
            color: rgba(0, 242, 170, 255),
        },
        Draw::Text {
            area: rect(200, 70, 120, 30),
            align: Align::Centre,
            text: "1.0x".into(),
            font: Font::Mono,
            size: 12.0,
            color: rgba(255, 255, 255, 255),
        },
    ]
}
