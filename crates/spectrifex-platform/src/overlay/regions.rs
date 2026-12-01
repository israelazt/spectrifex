//! Which parts of the window the overlay covers: the card and the title bar,
//! and little else. Only those are put over the video each frame.

use spectrifex_domain::layout::Rect;

fn right(r: &Rect) -> i64 {
    i64::from(r.x) + i64::from(r.width)
}

fn bottom(r: &Rect) -> i64 {
    i64::from(r.y) + i64::from(r.height)
}

/// Whether two rectangles share some pixels.
fn overlap(a: &Rect, b: &Rect) -> bool {
    i64::from(a.x) < right(b)
        && i64::from(b.x) < right(a)
        && i64::from(a.y) < bottom(b)
        && i64::from(b.y) < bottom(a)
}

fn union(a: &Rect, b: &Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    let (r, d) = (right(a).max(right(b)), bottom(a).max(bottom(b)));
    Rect {
        x,
        y,
        width: (r - i64::from(x)) as u32,
        height: (d - i64::from(y)) as u32,
    }
}

/// The rectangles that cover every one in `areas`, kept inside a window of
/// `size`: those that overlap are joined, so each pixel is put over the video
/// once. Empty ones are left out.
pub fn merge(areas: &[Rect], size: (u32, u32)) -> Vec<Rect> {
    let mut merged: Vec<Rect> = Vec::new();
    for area in areas.iter().filter_map(|a| clip(a, size)) {
        let mut joined = area;
        // Absorbing one can make it touch another that was apart before.
        while let Some(at) = merged.iter().position(|m| overlap(m, &joined)) {
            joined = union(&merged.swap_remove(at), &joined);
        }
        merged.push(joined);
    }
    merged.sort_by_key(|r| (r.y, r.x));
    merged
}

/// The part of `area` inside the window; `None` if there is none.
fn clip(area: &Rect, (width, height): (u32, u32)) -> Option<Rect> {
    let x = i64::from(area.x).max(0);
    let y = i64::from(area.y).max(0);
    let r = right(area).min(i64::from(width));
    let d = bottom(area).min(i64::from(height));
    (r > x && d > y).then(|| Rect {
        x: x as i32,
        y: y as i32,
        width: (r - x) as u32,
        height: (d - y) as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn rectangles_that_overlap_become_one() {
        let merged = merge(&[rect(0, 0, 10, 10), rect(5, 5, 10, 10)], (100, 100));
        assert_eq!(merged, vec![rect(0, 0, 15, 15)]);
    }

    #[test]
    fn apart_they_stay_two_and_come_in_order_from_the_top() {
        let merged = merge(&[rect(0, 50, 10, 10), rect(0, 0, 10, 10)], (100, 100));
        assert_eq!(merged, vec![rect(0, 0, 10, 10), rect(0, 50, 10, 10)]);
    }

    #[test]
    fn one_that_joins_two_apart_makes_them_all_one() {
        let areas = [rect(0, 0, 10, 10), rect(20, 0, 10, 10), rect(5, 0, 20, 5)];
        assert_eq!(merge(&areas, (100, 100)), vec![rect(0, 0, 30, 10)]);
    }

    #[test]
    fn what_is_outside_the_window_is_cut_and_what_is_empty_is_left_out() {
        let areas = [
            rect(-5, -5, 10, 10),
            rect(90, 90, 50, 50),
            rect(30, 30, 0, 4),
        ];
        assert_eq!(
            merge(&areas, (100, 100)),
            vec![rect(0, 0, 5, 5), rect(90, 90, 10, 10)]
        );
        assert!(merge(&[rect(200, 0, 5, 5)], (100, 100)).is_empty());
    }

    #[test]
    fn touching_edges_do_not_count_as_overlapping() {
        let merged = merge(&[rect(0, 0, 10, 10), rect(10, 0, 10, 10)], (100, 100));
        assert_eq!(merged.len(), 2);
    }
}
