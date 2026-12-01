//! What goes over the video: the title bar, the card and the texts. The
//! interface hands a list of things to draw; it is painted on a texture of its
//! own only when it changes, and the parts of that texture that have something
//! are put over the picture each frame (F7).

mod atlas;
mod batch;
mod buffer;
mod letters;
mod pipeline;
mod regions;
mod shader;

use std::sync::Arc;

use spectrifex_domain::draw::DrawList;
use spectrifex_domain::layout::Rect;
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11Texture2D, D3D11_BIND_RENDER_TARGET,
    D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

use crate::gpu::{Gpu, Target};
use batch::{Batch, Glyphs, Instance, COMPOSITE};
use buffer::InstanceBuffer;
use letters::Letters;
use pipeline::{created, failed, Pipeline, ATLAS_SIDE};

/// The overlay's own texture, the same size as the window.
struct Canvas {
    size: (u32, u32),
    target: ID3D11RenderTargetView,
    view: ID3D11ShaderResourceView,
}

pub struct Overlay {
    gpu: Arc<Gpu>,
    letters: Letters,
    glyphs: Glyphs,
    pipeline: Pipeline,
    buffer: InstanceBuffer,
    batch: Batch,
    list: DrawList,
    canvas: Option<Canvas>,
    /// The parts of the window that have something, once painted.
    regions: Vec<Rect>,
    /// The list is not on the texture yet.
    dirty: bool,
    /// The view of the back buffer last drawn on, and which one it was.
    back: Option<(usize, ID3D11RenderTargetView)>,
}

// SAFETY: its objects belong to a free threaded device and to the shared
// DirectWrite factory; after it is made, only the present thread, its single
// owner, uses it.
unsafe impl Send for Overlay {}

impl Overlay {
    /// `icons` is the bytes of the icon font, which live as long as the
    /// program.
    pub fn new(gpu: Arc<Gpu>, icons: &'static [u8]) -> Result<Self, String> {
        Ok(Self {
            pipeline: Pipeline::new(&gpu.device)?,
            letters: Letters::new(icons)?,
            glyphs: Glyphs::new(ATLAS_SIDE),
            buffer: InstanceBuffer::default(),
            batch: Batch::default(),
            list: DrawList::new(),
            canvas: None,
            regions: Vec::new(),
            dirty: false,
            back: None,
            gpu,
        })
    }

    /// What to show from now on; an empty list takes it away.
    pub fn set(&mut self, list: DrawList) {
        self.list = list;
        self.dirty = true;
    }

    /// The window has another size: what was painted no longer fits.
    pub fn resized(&mut self) {
        self.canvas = None;
        self.dirty = true;
    }

    /// Lets go of everything bound to the context and of the views of the
    /// back buffer: needed before the swapchain can be resized.
    pub fn let_go(&mut self) {
        self.back = None;
        // SAFETY: a plain call on a live context.
        unsafe { self.gpu.context.ClearState() };
    }

    /// Puts the overlay over what is drawn on `back`, which is `size` pixels.
    pub fn put_over(&mut self, back: &Target) -> Result<(), String> {
        if self.list.is_empty() {
            return Ok(());
        }
        let size = back.size;
        if self.dirty || self.canvas.as_ref().is_none_or(|c| c.size != size) {
            self.paint(size)?;
        }
        let (Some(canvas), false) = (&self.canvas, self.regions.is_empty()) else {
            return Ok(());
        };
        let view = canvas.view.clone();
        let target = self.back_view(back)?;
        let pieces: Vec<Instance> = self
            .regions
            .iter()
            .map(|r| Instance {
                area: [r.x as f32, r.y as f32, r.width as f32, r.height as f32],
                params: [COMPOSITE, 0.0, 0.0, 0.0],
                ..Instance::default()
            })
            .collect();
        self.draw(&target, size, Some(&view), &pieces)
    }

    /// Paints the list on the texture, and notes which parts have something.
    fn paint(&mut self, size: (u32, u32)) -> Result<(), String> {
        self.dirty = false;
        if self.canvas.as_ref().is_none_or(|c| c.size != size) {
            self.canvas = Some(self.canvas_of(size)?);
        }
        let Some(canvas) = &self.canvas else {
            return Ok(());
        };
        let target = canvas.target.clone();
        // SAFETY: a view of a live texture, and a colour that lives through it.
        unsafe { self.gpu.context.ClearRenderTargetView(&target, &[0.0; 4]) };
        self.batch
            .fill(&self.list, &self.letters, &mut self.glyphs)?;
        self.pipeline.upload(&self.gpu.context, &self.batch.uploads);
        self.regions = regions::merge(&self.batch.areas(), size);
        let instances = std::mem::take(&mut self.batch.instances);
        let drawn = self.draw(&target, size, None, &instances);
        self.batch.instances = instances;
        drawn
    }

    /// Draws `instances` on `target`.
    fn draw(
        &mut self,
        target: &ID3D11RenderTargetView,
        size: (u32, u32),
        overlay: Option<&ID3D11ShaderResourceView>,
        instances: &[Instance],
    ) -> Result<(), String> {
        if instances.is_empty() {
            return Ok(());
        }
        let context = &self.gpu.context;
        let viewport = D3D11_VIEWPORT {
            Width: size.0 as f32,
            Height: size.1 as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        // The overlay's texture cannot be read while it is drawn on.
        // SAFETY: plain settings with live objects, which live through the calls.
        unsafe {
            context.PSSetShaderResources(1, Some(&[None]));
            context.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            context.RSSetViewports(Some(&[viewport]));
        }
        self.pipeline.bind(context, size, overlay);
        self.buffer.upload(&self.gpu.device, context, instances)?;
        let count = u32::try_from(instances.len()).map_err(|_| "tarjeta: demasiado que pintar")?;
        // SAFETY: four corners for each instance, and the buffer holds `count`.
        unsafe { context.DrawInstanced(4, count, 0, 0) };
        Ok(())
    }

    fn canvas_of(&self, size: (u32, u32)) -> Result<Canvas, String> {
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
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let device = &self.gpu.device;
        let mut texture = None;
        // SAFETY: the description and the output live through the call.
        unsafe { device.CreateTexture2D(&description, None, Some(&mut texture)) }
            .map_err(failed("CreateTexture2D"))?;
        let texture: ID3D11Texture2D = created(texture)?;
        let (mut target, mut view) = (None, None);
        // SAFETY: the texture is of this device and the outputs live through
        // the calls.
        unsafe { device.CreateRenderTargetView(&texture, None, Some(&mut target)) }
            .map_err(failed("CreateRenderTargetView"))?;
        // SAFETY: the same.
        unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
            .map_err(failed("CreateShaderResourceView"))?;
        Ok(Canvas {
            size,
            target: created(target)?,
            view: created(view)?,
        })
    }

    /// The view to draw on the back buffer, made again only when it is
    /// another texture.
    fn back_view(&mut self, back: &Target) -> Result<ID3D11RenderTargetView, String> {
        let texture = back.texture();
        let id = texture.as_raw() as usize;
        if let Some((same, view)) = &self.back {
            if *same == id {
                return Ok(view.clone());
            }
        }
        let mut view = None;
        // SAFETY: the texture is a render target of this device and the output
        // lives through the call.
        unsafe {
            self.gpu
                .device
                .CreateRenderTargetView(texture, None, Some(&mut view))
        }
        .map_err(failed("CreateRenderTargetView"))?;
        let view = created(view)?;
        self.back = Some((id, view.clone()));
        Ok(view)
    }
}

#[cfg(test)]
mod tests;
