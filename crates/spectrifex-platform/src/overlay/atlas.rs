//! Room in the texture that holds the lines of text drawn so far. They are
//! packed in shelves: rows as tall as their first pictures, filled from the
//! left. Nothing is taken out one by one: when it is full it is emptied.

/// A picture's place in the texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Slot {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug)]
struct Shelf {
    top: u32,
    height: u32,
    used: u32,
}

#[derive(Debug)]
pub struct Atlas {
    /// The texture is square.
    side: u32,
    shelves: Vec<Shelf>,
}

impl Atlas {
    pub fn new(side: u32) -> Self {
        Self {
            side,
            shelves: Vec::new(),
        }
    }

    /// A place for a picture of this size. `None` when there is no room left:
    /// after [`Atlas::clear`] it fits, unless it is larger than the whole
    /// texture. A picture with nothing in it takes no room.
    pub fn insert(&mut self, width: u32, height: u32) -> Option<Slot> {
        if width == 0 || height == 0 {
            return Some(Slot::default());
        }
        let (x, y) = self.place(width, height)?;
        Some(Slot {
            x,
            y,
            width,
            height,
        })
    }

    pub fn clear(&mut self) {
        self.shelves.clear();
    }

    /// On the lowest shelf it fits in, or on a new one under the last.
    fn place(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let side = self.side;
        if width > side || height > side {
            return None;
        }
        let fitting = self
            .shelves
            .iter_mut()
            .filter(|shelf| shelf.height >= height && side - shelf.used >= width)
            .min_by_key(|shelf| shelf.height);
        if let Some(shelf) = fitting {
            let x = shelf.used;
            shelf.used += width;
            return Some((x, shelf.top));
        }
        let top = self.shelves.last().map_or(0, |s| s.top + s.height);
        if side - top < height {
            return None;
        }
        self.shelves.push(Shelf {
            top,
            height,
            used: width,
        });
        Some((0, top))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(slot: Option<Slot>) -> Option<(u32, u32)> {
        slot.map(|s| (s.x, s.y))
    }

    #[test]
    fn pictures_go_side_by_side_on_a_shelf_and_then_on_a_new_one() {
        let mut atlas = Atlas::new(100);
        assert_eq!(at(atlas.insert(60, 10)), Some((0, 0)));
        assert_eq!(at(atlas.insert(30, 8)), Some((60, 0)));
        assert_eq!(at(atlas.insert(50, 10)), Some((0, 10)));
    }

    #[test]
    fn a_picture_takes_the_lowest_shelf_it_fits_in() {
        let mut atlas = Atlas::new(100);
        assert_eq!(at(atlas.insert(90, 20)), Some((0, 0)));
        assert_eq!(at(atlas.insert(90, 8)), Some((0, 20)));
        assert_eq!(at(atlas.insert(10, 8)), Some((90, 20)));
    }

    #[test]
    fn a_full_atlas_says_so_and_has_room_again_once_emptied() {
        let mut atlas = Atlas::new(20);
        assert!(atlas.insert(20, 20).is_some());
        assert!(atlas.insert(1, 1).is_none());
        atlas.clear();
        assert_eq!(at(atlas.insert(1, 1)), Some((0, 0)));
    }

    #[test]
    fn one_larger_than_the_texture_never_fits() {
        let mut atlas = Atlas::new(20);
        assert!(atlas.insert(21, 1).is_none());
        atlas.clear();
        assert!(atlas.insert(21, 1).is_none());
    }

    #[test]
    fn a_picture_with_nothing_in_it_takes_no_room() {
        let mut atlas = Atlas::new(4);
        let space = atlas.insert(0, 5).expect("a slot");
        assert_eq!((space.width, space.height), (0, 0));
        assert!(atlas.insert(4, 4).is_some());
    }
}
