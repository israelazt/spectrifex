//! A list of things to draw as the rectangles the graphics card draws: one
//! instance each, whatever it is (a plain or rounded shape, a gradient, a glow,
//! a line of text). Their order is that of the list.

use std::collections::HashMap;

use spectrifex_domain::draw::{Align, Draw, DrawList, Rgba};
use spectrifex_domain::layout::Rect;
use spectrifex_domain::log_warn;

use super::atlas::{Atlas, Slot};
use super::letters::{Face, Letters};

/// What the pixel shader makes of an instance.
pub const SHAPE: f32 = 0.0;
pub const GRADIENT: f32 = 1.0;
pub const GLOW: f32 = 2.0;
pub const GLYPHS: f32 = 3.0;
/// A piece of the overlay's own texture, put over the window.
pub const COMPOSITE: f32 = 4.0;

/// One rectangle for the card to draw. The fields are what the shader reads.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Instance {
    /// Left, top, width, height, in pixels.
    pub area: [f32; 4],
    /// The colour, or the first of a gradient (straight, not premultiplied).
    pub color: [f32; 4],
    pub color_b: [f32; 4],
    pub color_c: [f32; 4],
    /// The same area in the atlas, for text.
    pub atlas: [f32; 4],
    /// The kind, the radius of the corners, how far a glow reaches and where
    /// the middle colour of a gradient is.
    pub params: [f32; 4],
}

/// The pixels of a new picture, for its place in the atlas.
#[derive(Debug, Clone, PartialEq)]
pub struct Upload {
    pub slot: Slot,
    pub coverage: Vec<u8>,
}

/// A line of text, as the atlas knows it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    face: Face,
    /// In 64ths of a pixel.
    size: u32,
    text: String,
}

/// Where a picture is in the atlas and how it sits on its pen.
#[derive(Debug, Clone, Copy)]
struct Placed {
    slot: Slot,
    left: i32,
    top: i32,
    advance: f32,
}

/// The lines of text drawn so far, and where their pictures are.
pub struct Glyphs {
    atlas: Atlas,
    placed: HashMap<Key, Placed>,
}

impl Glyphs {
    pub fn new(side: u32) -> Self {
        Self {
            atlas: Atlas::new(side),
            placed: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.atlas.clear();
        self.placed.clear();
    }

    /// `None` when the atlas is full.
    fn line(
        &mut self,
        letters: &Letters,
        key: Key,
        uploads: &mut Vec<Upload>,
    ) -> Result<Option<Placed>, String> {
        if let Some(found) = self.placed.get(&key) {
            return Ok(Some(*found));
        }
        let size = key.size as f32 / 64.0;
        let picture = letters.picture(key.face, size, &key.text)?;
        let Some(slot) = self.atlas.insert(picture.width, picture.height) else {
            return Ok(None);
        };
        let placed = Placed {
            slot,
            left: picture.left,
            top: picture.top,
            advance: picture.advance,
        };
        if slot.width > 0 {
            uploads.push(Upload {
                slot,
                coverage: picture.coverage,
            });
        }
        self.placed.insert(key, placed);
        Ok(Some(placed))
    }
}

#[derive(Default)]
pub struct Batch {
    pub instances: Vec<Instance>,
    pub uploads: Vec<Upload>,
}

fn straight(color: Rgba) -> [f32; 4] {
    [
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    ]
}

fn area(rect: Rect) -> [f32; 4] {
    [
        rect.x as f32,
        rect.y as f32,
        rect.width as f32,
        rect.height as f32,
    ]
}

impl Batch {
    /// Turns `list` into instances, replacing what was there. When the atlas
    /// has no room for a line it is emptied and the list starts over, once.
    pub fn fill(
        &mut self,
        list: &DrawList,
        letters: &Letters,
        glyphs: &mut Glyphs,
    ) -> Result<(), String> {
        for attempt in 0..2 {
            self.instances.clear();
            self.uploads.clear();
            if self.try_fill(list, letters, glyphs)? {
                return Ok(());
            }
            if attempt == 0 {
                glyphs.clear();
            }
        }
        log_warn!("the atlas of letters is too small for what is drawn");
        Ok(())
    }

    /// Whether everything fitted.
    fn try_fill(
        &mut self,
        list: &DrawList,
        letters: &Letters,
        glyphs: &mut Glyphs,
    ) -> Result<bool, String> {
        for item in list {
            if !self.add(item, letters, glyphs)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether `item` fitted: only text can fail to.
    fn add(&mut self, item: &Draw, letters: &Letters, glyphs: &mut Glyphs) -> Result<bool, String> {
        match item {
            Draw::RoundedRect {
                area,
                radius,
                color,
            } => self.shape(*area, *radius, *color),
            Draw::Circle { area, color } => {
                self.shape(*area, area.width.min(area.height) as f32 / 2.0, *color);
            }
            Draw::Gradient {
                area,
                radius,
                stops,
            } => self.gradient(*area, *radius, stops),
            Draw::Glow {
                area,
                radius,
                spread,
                color,
            } => self.glow(*area, *radius, *spread, *color),
            Draw::Text {
                area,
                align,
                text,
                font,
                size,
                color,
            } => {
                let face = (Face::of(*font), *size);
                return self.text(letters, glyphs, face, (*area, *align), text, *color);
            }
            Draw::Icon {
                area,
                glyph,
                size,
                color,
            } => return self.icon(letters, glyphs, *area, *glyph, *size, *color),
        }
        Ok(true)
    }

    fn push(&mut self, area: [f32; 4], color: Rgba, kind: f32, radius: f32) -> &mut Instance {
        self.instances.push(Instance {
            area,
            color: straight(color),
            params: [kind, radius, 0.0, 0.0],
            ..Instance::default()
        });
        let last = self.instances.len() - 1;
        &mut self.instances[last]
    }

    fn shape(&mut self, rect: Rect, radius: f32, color: Rgba) {
        if rect.width > 0 && rect.height > 0 {
            self.push(area(rect), color, SHAPE, radius);
        }
    }

    fn gradient(&mut self, rect: Rect, radius: f32, stops: &[spectrifex_domain::draw::Stop]) {
        let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
            return;
        };
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        // Up to three colours: the middle one decides where the second part
        // of the gradient starts.
        let middle = stops.get(1).filter(|_| stops.len() > 2).unwrap_or(last);
        let at = middle.at.clamp(0.001, 0.999);
        let instance = self.push(area(rect), first.color, GRADIENT, radius);
        instance.color_b = straight(middle.color);
        instance.color_c = straight(last.color);
        instance.params[3] = at;
    }

    fn glow(&mut self, rect: Rect, radius: f32, spread: f32, color: Rgba) {
        if rect.width == 0 || rect.height == 0 || spread <= 0.0 {
            return;
        }
        let mut grown = area(rect);
        grown[0] -= spread;
        grown[1] -= spread;
        grown[2] += 2.0 * spread;
        grown[3] += 2.0 * spread;
        self.push(grown, color, GLOW, radius).params[2] = spread;
    }

    /// Whether the line fitted in the atlas.
    fn text(
        &mut self,
        letters: &Letters,
        glyphs: &mut Glyphs,
        (face, size): (Face, f32),
        (room, align): (Rect, Align),
        text: &str,
        color: Rgba,
    ) -> Result<bool, String> {
        let Some(line) = self.line(letters, glyphs, face, size, text)? else {
            return Ok(false);
        };
        let (above, below) = letters.reach(face, size);
        let baseline = room.y as f32 + room.height as f32 / 2.0 + (above - below) / 2.0;
        let pen = match align {
            Align::Left => room.x as f32,
            Align::Centre => room.x as f32 + (room.width as f32 - line.advance) / 2.0,
        };
        self.glyph_at(
            line,
            (pen + line.left as f32).round(),
            (baseline + line.top as f32).round(),
            color,
        );
        Ok(true)
    }

    /// An icon, centred by what is drawn of it, not by its advance.
    fn icon(
        &mut self,
        letters: &Letters,
        glyphs: &mut Glyphs,
        room: Rect,
        glyph: char,
        size: f32,
        color: Rgba,
    ) -> Result<bool, String> {
        let text = glyph.to_string();
        let Some(line) = self.line(letters, glyphs, Face::Icons, size, &text)? else {
            return Ok(false);
        };
        let x = room.x as f32 + (room.width as f32 - line.slot.width as f32) / 2.0;
        let y = room.y as f32 + (room.height as f32 - line.slot.height as f32) / 2.0;
        self.glyph_at(line, x.round(), y.round(), color);
        Ok(true)
    }

    fn line(
        &mut self,
        letters: &Letters,
        glyphs: &mut Glyphs,
        face: Face,
        size: f32,
        text: &str,
    ) -> Result<Option<Placed>, String> {
        let key = Key {
            face,
            size: (size * 64.0).round() as u32,
            text: text.to_string(),
        };
        glyphs.line(letters, key, &mut self.uploads)
    }

    fn glyph_at(&mut self, line: Placed, x: f32, y: f32, color: Rgba) {
        if line.slot.width == 0 {
            return;
        }
        let (w, h) = (line.slot.width as f32, line.slot.height as f32);
        let instance = self.push([x, y, w, h], color, GLYPHS, 0.0);
        instance.atlas = [line.slot.x as f32, line.slot.y as f32, w, h];
    }

    /// The part of the window each instance covers.
    pub fn areas(&self) -> Vec<Rect> {
        self.instances
            .iter()
            .map(|i| Rect {
                x: i.area[0].floor() as i32,
                y: i.area[1].floor() as i32,
                width: (i.area[2] + (i.area[0] - i.area[0].floor())).ceil() as u32,
                height: (i.area[3] + (i.area[1] - i.area[1].floor())).ceil() as u32,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
