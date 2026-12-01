//! The letters of the interface, with DirectWrite: the words and the numbers
//! are of Windows, and the icons are Lucide, loaded from memory as a font only
//! this program sees (it is never installed). Each line becomes one picture of
//! coverage: a byte per pixel, smoothed in greys.

use std::mem::ManuallyDrop;

use spectrifex_domain::draw::Font;
use windows::core::{Interface, BOOL, PCWSTR};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXTURE_ALIASED_1x1, DWriteCreateFactory, IDWriteFactory2, IDWriteFactory5,
    IDWriteFontCollection, IDWriteFontFace, IDWriteFontFamily, IDWriteInMemoryFontFileLoader,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FACE_TYPE_TRUETYPE, DWRITE_FONT_METRICS,
    DWRITE_FONT_SIMULATIONS_NONE, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_GLYPH_METRICS,
    DWRITE_GLYPH_RUN, DWRITE_GRID_FIT_MODE_DEFAULT, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};

/// The font of the interface's words: the one of Windows 11, or else the one
/// of Windows 10.
const WORDS: [&str; 2] = ["Segoe UI Variable Text", "Segoe UI"];
/// That of the numbers; Consolas is in every Windows.
const NUMBERS: [&str; 2] = ["Cascadia Mono", "Consolas"];

/// Which face a line is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Ui,
    UiBold,
    Mono,
    MonoBold,
    Icons,
}

impl Face {
    const COUNT: usize = 5;

    pub fn of(font: Font) -> Self {
        match font {
            Font::Ui => Self::Ui,
            Font::UiBold => Self::UiBold,
            Font::Mono => Self::Mono,
            Font::MonoBold => Self::MonoBold,
        }
    }
}

/// The picture of a line: its pixels, where it goes from the pen and how far
/// the pen moves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picture {
    /// From the pen to the left side, and from the baseline to the top.
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub coverage: Vec<u8>,
    /// The width of the line, pen to pen.
    pub advance: f32,
}

/// What a face says of itself, in design units.
struct Loaded {
    face: IDWriteFontFace,
    units_per_em: f32,
    ascent: f32,
    descent: f32,
}

pub struct Letters {
    factory: IDWriteFactory2,
    faces: Vec<Loaded>,
    /// The icon font's file stays registered while the faces live.
    _loader: IDWriteInMemoryFontFileLoader,
}

fn failed(call: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |error| format!("letras, {call}: {error}")
}

impl Letters {
    /// `icons` is the bytes of the icon font; it lives as long as the program.
    pub fn new(icons: &'static [u8]) -> Result<Self, String> {
        // SAFETY: it only takes the kind of factory.
        let factory: IDWriteFactory2 = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .map_err(failed("DWriteCreateFactory"))?;
        let mut collection = None;
        // SAFETY: the output lives through the call.
        unsafe { factory.GetSystemFontCollection(&mut collection, false) }
            .map_err(failed("GetSystemFontCollection"))?;
        let collection = collection.ok_or("DirectWrite no dio las fuentes del sistema")?;
        let words = installed(&collection, &WORDS)?;
        let numbers = installed(&collection, &NUMBERS)?;
        let (icon_face, loader) = in_memory(&factory, icons)?;
        let faces = vec![
            of_family(&words, DWRITE_FONT_WEIGHT_REGULAR)?,
            of_family(&words, DWRITE_FONT_WEIGHT_BOLD)?,
            of_family(&numbers, DWRITE_FONT_WEIGHT_REGULAR)?,
            of_family(&numbers, DWRITE_FONT_WEIGHT_BOLD)?,
            loaded(icon_face)?,
        ];
        debug_assert_eq!(faces.len(), Face::COUNT);
        Ok(Self {
            factory,
            faces,
            _loader: loader,
        })
    }

    fn face(&self, face: Face) -> &Loaded {
        &self.faces[face as usize]
    }

    /// How far above and below the baseline a line of letters of `size` pixels
    /// reaches, both positive.
    pub fn reach(&self, face: Face, size: f32) -> (f32, f32) {
        let face = self.face(face);
        (
            face.ascent * size / face.units_per_em,
            face.descent * size / face.units_per_em,
        )
    }

    /// The picture of `text` in letters of `size` pixels, with the pen at 0, 0
    /// on the baseline.
    pub fn picture(&self, face: Face, size: f32, text: &str) -> Result<Picture, String> {
        let loaded = self.face(face);
        let codes: Vec<u32> = text.chars().map(u32::from).collect();
        let mut glyphs = vec![0u16; codes.len()];
        if !codes.is_empty() {
            // SAFETY: as many glyphs out as code points in, both alive.
            unsafe {
                loaded
                    .face
                    .GetGlyphIndices(codes.as_ptr(), codes.len() as u32, glyphs.as_mut_ptr())
            }
            .map_err(failed("GetGlyphIndices"))?;
        }
        let advances = glyphs
            .iter()
            .map(|&glyph| Ok(design_advance(&loaded.face, glyph)? * size / loaded.units_per_em))
            .collect::<Result<Vec<f32>, String>>()?;
        let advance = advances.iter().sum();
        if glyphs.is_empty() {
            return Ok(Picture::default());
        }
        self.rasterize(loaded, size, &glyphs, &advances, advance)
    }

    fn rasterize(
        &self,
        loaded: &Loaded,
        size: f32,
        glyphs: &[u16],
        advances: &[f32],
        advance: f32,
    ) -> Result<Picture, String> {
        let mut run = DWRITE_GLYPH_RUN {
            fontFace: ManuallyDrop::new(Some(loaded.face.clone())),
            fontEmSize: size,
            glyphCount: glyphs.len() as u32,
            glyphIndices: glyphs.as_ptr(),
            glyphAdvances: advances.as_ptr(),
            ..Default::default()
        };
        // SAFETY: the run, with the glyphs and advances it points to, lives
        // through the call, which keeps no pointer to them.
        let analysis = unsafe {
            self.factory.CreateGlyphRunAnalysis(
                &run,
                None,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                DWRITE_MEASURING_MODE_NATURAL,
                DWRITE_GRID_FIT_MODE_DEFAULT,
                DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                0.0,
                0.0,
            )
        };
        // SAFETY: put there above and not used again.
        unsafe { ManuallyDrop::drop(&mut run.fontFace) };
        let analysis = analysis.map_err(failed("CreateGlyphRunAnalysis"))?;
        // SAFETY: a plain query of a live analysis.
        let bounds = unsafe { analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1) }
            .map_err(failed("GetAlphaTextureBounds"))?;
        let side = |from: i32, to: i32| u32::try_from(to.saturating_sub(from)).unwrap_or(0);
        let (width, height) = (
            side(bounds.left, bounds.right),
            side(bounds.top, bounds.bottom),
        );
        let mut coverage = vec![0u8; width as usize * height as usize];
        if !coverage.is_empty() {
            // SAFETY: a byte for each pixel of the bounds, which this kind of
            // texture takes; both live through the call.
            unsafe {
                analysis.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &bounds, &mut coverage)
            }
            .map_err(failed("CreateAlphaTexture"))?;
        }
        Ok(Picture {
            left: bounds.left,
            top: bounds.top,
            width,
            height,
            coverage,
            advance,
        })
    }
}

/// The first of `names` that is installed.
fn installed(
    collection: &IDWriteFontCollection,
    names: &[&str],
) -> Result<IDWriteFontFamily, String> {
    for name in names {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut index = 0;
        let mut exists = BOOL::default();
        // SAFETY: the name ends in zero and lives through the call, as both
        // outputs.
        unsafe { collection.FindFamilyName(PCWSTR(wide.as_ptr()), &mut index, &mut exists) }
            .map_err(failed("FindFamilyName"))?;
        if exists.as_bool() {
            // SAFETY: the index is the one the collection just gave.
            return unsafe { collection.GetFontFamily(index) }.map_err(failed("GetFontFamily"));
        }
    }
    Err(format!(
        "none of these fonts is installed: {}",
        names.join(", ")
    ))
}

fn of_family(family: &IDWriteFontFamily, weight: DWRITE_FONT_WEIGHT) -> Result<Loaded, String> {
    // SAFETY: plain values.
    let font = unsafe {
        family.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)
    }
    .map_err(failed("GetFirstMatchingFont"))?;
    // SAFETY: a plain query of a live font.
    loaded(unsafe { font.CreateFontFace() }.map_err(failed("CreateFontFace"))?)
}

fn loaded(face: IDWriteFontFace) -> Result<Loaded, String> {
    let mut metrics = DWRITE_FONT_METRICS::default();
    // SAFETY: the output lives through the call.
    unsafe { face.GetMetrics(&mut metrics) };
    Ok(Loaded {
        face,
        units_per_em: f32::from(metrics.designUnitsPerEm),
        ascent: f32::from(metrics.ascent),
        descent: f32::from(metrics.descent),
    })
}

/// The icon font from the bytes the program carries: its face, and the loader
/// that has to outlive it.
fn in_memory(
    factory: &IDWriteFactory2,
    bytes: &'static [u8],
) -> Result<(IDWriteFontFace, IDWriteInMemoryFontFileLoader), String> {
    let factory5: IDWriteFactory5 = factory.cast().map_err(failed("IDWriteFactory5"))?;
    // SAFETY: a plain call on a live factory.
    let loader = unsafe { factory5.CreateInMemoryFontFileLoader() }
        .map_err(failed("CreateInMemoryFontFileLoader"))?;
    // SAFETY: the loader is alive and is kept as long as the factory is used.
    unsafe { factory5.RegisterFontFileLoader(&loader) }
        .map_err(failed("RegisterFontFileLoader"))?;
    let length = u32::try_from(bytes.len()).map_err(|_| "the icon font is too large")?;
    // SAFETY: the bytes are static, so they outlive the file that points at
    // them, and `length` is theirs.
    let file = unsafe {
        loader.CreateInMemoryFontFileReference(
            &factory5,
            bytes.as_ptr().cast(),
            length,
            None::<&windows::core::IUnknown>,
        )
    }
    .map_err(failed("CreateInMemoryFontFileReference"))?;
    // SAFETY: the one file is alive through the call.
    let face = unsafe {
        factory5.CreateFontFace(
            DWRITE_FONT_FACE_TYPE_TRUETYPE,
            &[Some(file)],
            0,
            DWRITE_FONT_SIMULATIONS_NONE,
        )
    }
    .map_err(failed("CreateFontFace"))?;
    Ok((face, loader))
}

fn design_advance(face: &IDWriteFontFace, glyph: u16) -> Result<f32, String> {
    let mut metrics = DWRITE_GLYPH_METRICS::default();
    // SAFETY: one glyph in and one set of metrics out, both alive.
    unsafe { face.GetDesignGlyphMetrics(&glyph, 1, &mut metrics, false) }
        .map_err(failed("GetDesignGlyphMetrics"))?;
    Ok(metrics.advanceWidth as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICONS: &[u8] = include_bytes!("../../../spectrifex-ui/assets/fonts/lucide.ttf");

    fn letters() -> Letters {
        Letters::new(ICONS).expect("DirectWrite and the fonts of Windows")
    }

    fn ink(picture: &Picture) -> u64 {
        picture.coverage.iter().map(|&c| u64::from(c)).sum()
    }

    #[test]
    fn a_word_has_a_picture_with_pixels_and_a_width() {
        let picture = letters()
            .picture(Face::Ui, 16.0, "Spectrifex")
            .expect("a picture");
        assert!(picture.width > 40 && picture.height > 6, "{picture:?}");
        assert!(ink(&picture) > 0);
        assert!(picture.advance > 40.0);
        assert_eq!(
            picture.coverage.len(),
            picture.width as usize * picture.height as usize
        );
    }

    #[test]
    fn bigger_letters_make_a_bigger_picture() {
        let letters = letters();
        let small = letters.picture(Face::Ui, 12.0, "Hola").expect("small");
        let large = letters.picture(Face::Ui, 24.0, "Hola").expect("large");
        assert!(large.width > small.width && large.height > small.height);
    }

    #[test]
    fn the_numbers_all_have_the_same_width() {
        let letters = letters();
        let wide = letters
            .picture(Face::Mono, 15.0, "00:00:00")
            .expect("zeros");
        let other = letters.picture(Face::Mono, 15.0, "11:11:11").expect("ones");
        assert!((wide.advance - other.advance).abs() < 0.01);
    }

    #[test]
    fn a_space_has_a_width_and_no_pixels() {
        let picture = letters().picture(Face::Ui, 16.0, " ").expect("a space");
        assert!(picture.advance > 1.0);
        assert_eq!((picture.width, picture.height), (0, 0));
    }

    #[test]
    fn an_empty_line_is_an_empty_picture() {
        assert_eq!(
            letters().picture(Face::Ui, 16.0, ""),
            Ok(Picture::default())
        );
    }

    #[test]
    fn the_play_icon_has_pixels_and_roughly_the_size_asked() {
        let play = letters()
            .picture(Face::Icons, 24.0, "\u{e13c}")
            .expect("the icon");
        assert!(ink(&play) > 0);
        assert!(play.width >= 8 && play.width <= 26, "{play:?}");
        assert!(play.height >= 8 && play.height <= 26, "{play:?}");
    }

    #[test]
    fn the_text_has_room_above_and_below_its_baseline() {
        let (above, below) = letters().reach(Face::Ui, 16.0);
        assert!(above > 8.0 && below > 1.0 && above < 24.0);
    }
}
