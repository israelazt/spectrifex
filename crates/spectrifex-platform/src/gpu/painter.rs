//! Draws a decoded frame on a render target with the fixed function video
//! processor: colours, scaling and cropping happen there, never in the
//! processor of the PC.

use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::sync::Arc;

use spectrifex_domain::color::ColorSpaceId;
use spectrifex_domain::layout::Rect;
use windows::core::Interface;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::Gpu;

/// A texture the processor writes to.
pub struct Target {
    texture: ID3D11Texture2D,
    pub size: (u32, u32),
}

impl Target {
    /// `texture` must be a render target of `size`.
    pub fn new(texture: ID3D11Texture2D, size: (u32, u32)) -> Self {
        Self { texture, size }
    }

    pub fn texture(&self) -> &ID3D11Texture2D {
        &self.texture
    }
}

/// What to draw.
pub struct Picture<'a> {
    /// The texture and the slice of it that holds the picture.
    pub texture: &'a ID3D11Texture2D,
    pub slice: u32,
    /// The visible part: a decoder's texture is usually larger.
    pub size: (u32, u32),
    pub color: ColorSpaceId,
}

/// The processor made for one pair of sizes.
struct Processor {
    video: (u32, u32),
    output: (u32, u32),
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    /// One view per texture and slice.
    inputs: HashMap<(usize, u32), ID3D11VideoProcessorInputView>,
    /// One per target texture.
    outputs: HashMap<usize, ID3D11VideoProcessorOutputView>,
}

pub struct VideoPainter {
    gpu: Arc<Gpu>,
    processor: Option<Processor>,
}

fn failed(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |error| format!("vídeo, {what}: {error}")
}

impl VideoPainter {
    pub fn new(gpu: Arc<Gpu>) -> Self {
        Self {
            gpu,
            processor: None,
        }
    }

    /// Lets go of every view of the targets: needed before a swapchain can be
    /// resized.
    pub fn forget_targets(&mut self) {
        if let Some(processor) = &mut self.processor {
            processor.outputs.clear();
        }
    }

    /// Draws `picture` into `area` of the target; the rest of the target goes
    /// black.
    pub fn paint(
        &mut self,
        picture: &Picture<'_>,
        target: &Target,
        area: Rect,
    ) -> Result<(), String> {
        let current = self
            .processor
            .as_ref()
            .is_some_and(|p| p.video == picture.size && p.output == target.size);
        if !current {
            self.processor = Some(Processor::new(&self.gpu, picture.size, target.size)?);
        }
        let Some(processor) = self.processor.as_mut() else {
            return Err("vídeo: sin procesador".into());
        };
        let input = processor.input(&self.gpu, picture.texture, picture.slice)?;
        let output = processor.output(&self.gpu, &target.texture)?;
        processor.set_state(&self.gpu, picture, area);
        processor.blit(&self.gpu, input, &output)
    }
}

impl Processor {
    fn new(gpu: &Gpu, video: (u32, u32), output: (u32, u32)) -> Result<Self, String> {
        // Only a hint for the driver: the pace comes from each frame's time.
        let rate = DXGI_RATIONAL {
            Numerator: 30,
            Denominator: 1,
        };
        let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: video.0,
            InputHeight: video.1,
            OutputFrameRate: rate,
            OutputWidth: output.0,
            OutputHeight: output.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        // SAFETY: a complete descriptor that lives during the call.
        let enumerator = unsafe { gpu.video_device.CreateVideoProcessorEnumerator(&desc) }
            .map_err(failed("enumerador"))?;
        // SAFETY: the enumerator just made; 0 is its first rate conversion.
        let processor = unsafe { gpu.video_device.CreateVideoProcessor(&enumerator, 0) }
            .map_err(failed("procesador"))?;
        // SAFETY: the state of our own processor. The driver's own
        // "improvements" would change the picture and cost power.
        unsafe {
            gpu.video_context
                .VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            gpu.video_context.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
            );
        }
        Ok(Self {
            video,
            output,
            enumerator,
            processor,
            inputs: HashMap::new(),
            outputs: HashMap::new(),
        })
    }

    fn input(
        &mut self,
        gpu: &Gpu,
        texture: &ID3D11Texture2D,
        slice: u32,
    ) -> Result<ID3D11VideoProcessorInputView, String> {
        let key = (texture.as_raw() as usize, slice);
        if let Some(view) = self.inputs.get(&key) {
            return Ok(view.clone());
        }
        let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: slice,
                },
            },
        };
        let mut view = None;
        // SAFETY: a live texture and enumerator and an out pointer.
        unsafe {
            gpu.video_device.CreateVideoProcessorInputView(
                texture,
                &self.enumerator,
                &desc,
                Some(&mut view),
            )
        }
        .map_err(failed("vista de entrada"))?;
        let view = view.ok_or("vídeo: sin vista de entrada")?;
        // The view keeps the texture alive, so its address stays its own.
        self.inputs.insert(key, view.clone());
        Ok(view)
    }

    fn output(
        &mut self,
        gpu: &Gpu,
        texture: &ID3D11Texture2D,
    ) -> Result<ID3D11VideoProcessorOutputView, String> {
        let key = texture.as_raw() as usize;
        if let Some(view) = self.outputs.get(&key) {
            return Ok(view.clone());
        }
        let desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            Anonymous: Default::default(),
        };
        let mut view = None;
        // SAFETY: a live render target; mip 0 is the zeroed union.
        unsafe {
            gpu.video_device.CreateVideoProcessorOutputView(
                texture,
                &self.enumerator,
                &desc,
                Some(&mut view),
            )
        }
        .map_err(failed("vista de salida"))?;
        let view = view.ok_or("vídeo: sin vista de salida")?;
        self.outputs.insert(key, view.clone());
        Ok(view)
    }

    fn set_state(&self, gpu: &Gpu, picture: &Picture<'_>, area: Rect) {
        let context = &gpu.video_context;
        let visible = RECT {
            left: 0,
            top: 0,
            right: picture.size.0 as i32,
            bottom: picture.size.1 as i32,
        };
        let destination = RECT {
            left: area.x,
            top: area.y,
            right: area.x + area.width as i32,
            bottom: area.y + area.height as i32,
        };
        // SAFETY: the state of our own processor, from values that live
        // through each call.
        unsafe {
            context.VideoProcessorSetStreamColorSpace1(
                &self.processor,
                0,
                dxgi_color_space(picture.color),
            );
            context.VideoProcessorSetStreamSourceRect(&self.processor, 0, true, Some(&visible));
            context.VideoProcessorSetStreamDestRect(&self.processor, 0, true, Some(&destination));
        }
    }

    fn blit(
        &self,
        gpu: &Gpu,
        input: ID3D11VideoProcessorInputView,
        output: &ID3D11VideoProcessorOutputView,
    ) -> Result<(), String> {
        let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(input)),
            ..Default::default()
        }];
        // SAFETY: live views made from this processor's enumerator.
        let drawn = unsafe {
            gpu.video_context
                .VideoProcessorBlt(&self.processor, output, 0, &streams)
        };
        // SAFETY: the reference put in the array is released here, once.
        unsafe { ManuallyDrop::drop(&mut streams[0].pInputSurface) };
        drawn.map_err(failed("pintar"))
    }
}

/// What DXGI calls each colour space. It has no full range for HDR10.
fn dxgi_color_space(color: ColorSpaceId) -> DXGI_COLOR_SPACE_TYPE {
    use ColorSpaceId as Id;
    match color {
        Id::Bt601Limited => DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P601,
        Id::Bt601Full => DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P601,
        Id::Bt709Limited => DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
        Id::Bt709Full => DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P709,
        Id::Bt2020Limited => DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P2020,
        Id::Bt2020Full => DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P2020,
        Id::Bt2020PqLimited | Id::Bt2020PqFull => DXGI_COLOR_SPACE_YCBCR_STUDIO_G2084_LEFT_P2020,
    }
}

#[cfg(test)]
mod tests;
