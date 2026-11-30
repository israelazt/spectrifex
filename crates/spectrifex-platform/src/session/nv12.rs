//! Writes a software decoded picture as NV12: the luma rows and then the chroma
//! rows with U and V one after the other. Only copies, no conversion.

/// A plane of a picture: its bytes and how far apart its rows are.
#[derive(Clone, Copy)]
pub struct Plane<'a> {
    pub bytes: &'a [u8],
    pub stride: usize,
}

/// The chroma of a 4:2:0 picture, as the decoder lays it out.
pub enum Chroma<'a> {
    /// U and V in a plane each.
    Planar(Plane<'a>, Plane<'a>),
    /// Already interleaved, as NV12 wants it.
    Interleaved(Plane<'a>),
}

/// The size of a picture in luma pixels.
#[derive(Debug, Clone, Copy)]
pub struct Size {
    pub width: usize,
    pub height: usize,
}

impl Size {
    pub fn chroma_width(self) -> usize {
        self.width.div_ceil(2)
    }

    pub fn chroma_height(self) -> usize {
        self.height.div_ceil(2)
    }
}

/// Where the picture goes: rows `pitch` bytes apart, `luma_rows` of them before
/// the chroma starts.
pub struct Target<'a> {
    pub bytes: &'a mut [u8],
    pub pitch: usize,
    pub luma_rows: usize,
}

/// Copies `luma` and `chroma` of a picture of `size` into `target`. `false`,
/// with nothing promised about the target, when something does not fit.
pub fn write(target: &mut Target<'_>, size: Size, luma: Plane<'_>, chroma: &Chroma<'_>) -> bool {
    let pitch = target.pitch;
    let chroma_bytes = size.chroma_width() * 2;
    if pitch < size.width.max(chroma_bytes) || target.luma_rows < size.height {
        return false;
    }
    let Some(start) = pitch.checked_mul(target.luma_rows) else {
        return false;
    };
    if target.bytes.len() < start + pitch * size.chroma_height() {
        return false;
    }
    let (top, bottom) = target.bytes.split_at_mut(start);
    copy_rows(top, pitch, luma, size.width, size.height)
        && match chroma {
            Chroma::Interleaved(uv) => {
                copy_rows(bottom, pitch, *uv, chroma_bytes, size.chroma_height())
            }
            Chroma::Planar(u, v) => interleave(bottom, pitch, *u, *v, size),
        }
}

fn row(plane: Plane<'_>, index: usize, length: usize) -> Option<&[u8]> {
    let from = index.checked_mul(plane.stride)?;
    plane.bytes.get(from..from.checked_add(length)?)
}

fn copy_rows(to: &mut [u8], pitch: usize, from: Plane<'_>, length: usize, rows: usize) -> bool {
    to.chunks_mut(pitch).take(rows).enumerate().all(|(n, out)| {
        row(from, n, length)
            .map(|bytes| out[..length].copy_from_slice(bytes))
            .is_some()
    })
}

fn interleave(to: &mut [u8], pitch: usize, u: Plane<'_>, v: Plane<'_>, size: Size) -> bool {
    let width = size.chroma_width();
    to.chunks_mut(pitch)
        .take(size.chroma_height())
        .enumerate()
        .all(|(n, out)| {
            let (Some(u), Some(v)) = (row(u, n, width), row(v, n, width)) else {
                return false;
            };
            for (pair, (&u, &v)) in out.as_chunks_mut::<2>().0.iter_mut().zip(u.iter().zip(v)) {
                pair[0] = u;
                pair[1] = v;
            }
            true
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(bytes: &[u8], stride: usize) -> Plane<'_> {
        Plane { bytes, stride }
    }

    const SIZE: Size = Size {
        width: 4,
        height: 2,
    };

    #[test]
    fn planar_chroma_is_interleaved_after_the_luma_rows() {
        // Rows with a byte of padding, in and out.
        let luma = [1, 2, 3, 4, 0, 5, 6, 7, 8, 0];
        let (u, v) = ([10, 11, 0], [20, 21, 0]);
        let mut bytes = [99u8; 6 * 4];
        let mut target = Target {
            bytes: &mut bytes,
            pitch: 6,
            luma_rows: 3,
        };
        let chroma = Chroma::Planar(plane(&u, 3), plane(&v, 3));
        assert!(write(&mut target, SIZE, plane(&luma, 5), &chroma));
        assert_eq!(bytes[..4], [1, 2, 3, 4]);
        assert_eq!(bytes[6..10], [5, 6, 7, 8]);
        assert_eq!(bytes[18..22], [10, 20, 11, 21]);
        assert_eq!(bytes[4], 99, "the padding is left alone");
    }

    #[test]
    fn interleaved_chroma_is_copied_as_it_is() {
        let luma = [0u8; 8];
        let uv = [10, 20, 11, 21];
        let mut bytes = [0u8; 4 * 3];
        let mut target = Target {
            bytes: &mut bytes,
            pitch: 4,
            luma_rows: 2,
        };
        let chroma = Chroma::Interleaved(plane(&uv, 4));
        assert!(write(&mut target, SIZE, plane(&luma, 4), &chroma));
        assert_eq!(bytes[8..], uv);
    }

    #[test]
    fn what_does_not_fit_is_refused() {
        let luma = [0u8; 8];
        let uv = [0u8; 4];
        let chroma = Chroma::Interleaved(plane(&uv, 4));
        let try_with = |length: usize, pitch, luma_rows, luma: &[u8]| {
            let mut bytes = vec![0u8; length];
            let mut target = Target {
                bytes: &mut bytes,
                pitch,
                luma_rows,
            };
            write(&mut target, SIZE, plane(luma, 4), &chroma)
        };
        assert!(try_with(12, 4, 2, &luma));
        assert!(!try_with(11, 4, 2, &luma), "target too short");
        assert!(!try_with(12, 3, 2, &luma), "rows too narrow");
        assert!(!try_with(12, 4, 1, &luma), "too few luma rows");
        assert!(!try_with(12, 4, 2, &luma[..7]), "source too short");
    }
}
