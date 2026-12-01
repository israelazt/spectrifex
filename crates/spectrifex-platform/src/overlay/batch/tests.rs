use spectrifex_domain::draw::{Align, Draw, Font, Rgba, Stop};
use spectrifex_domain::layout::Rect;

use super::*;

const ICONS: &[u8] = include_bytes!("../../../../spectrifex-ui/assets/fonts/lucide.ttf");
const WHITE: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn letters() -> Letters {
    Letters::new(ICONS).expect("DirectWrite and the fonts of Windows")
}

fn filled(list: &[Draw]) -> Batch {
    let mut batch = Batch::default();
    let mut glyphs = Glyphs::new(512);
    batch
        .fill(&list.to_vec(), &letters(), &mut glyphs)
        .expect("fills");
    batch
}

fn text(area: Rect, align: Align, words: &str) -> Draw {
    Draw::Text {
        area,
        align,
        text: words.into(),
        font: Font::Ui,
        size: 16.0,
        color: WHITE,
    }
}

#[test]
fn the_instances_come_in_the_order_of_the_list() {
    let batch = filled(&[
        Draw::RoundedRect {
            area: rect(0, 0, 10, 10),
            radius: 3.0,
            color: WHITE,
        },
        Draw::Glow {
            area: rect(0, 0, 10, 10),
            radius: 3.0,
            spread: 4.0,
            color: WHITE,
        },
        text(rect(0, 0, 100, 20), Align::Left, "Hola"),
    ]);
    let kinds: Vec<f32> = batch.instances.iter().map(|i| i.params[0]).collect();
    assert_eq!(kinds, vec![SHAPE, GLOW, GLYPHS]);
}

#[test]
fn a_circle_is_a_shape_whose_radius_is_half_its_side() {
    let batch = filled(&[Draw::Circle {
        area: rect(5, 5, 44, 44),
        color: WHITE,
    }]);
    assert_eq!(batch.instances[0].params[..2], [SHAPE, 22.0]);
}

#[test]
fn a_glow_grows_the_rectangle_by_its_spread_on_every_side() {
    let batch = filled(&[Draw::Glow {
        area: rect(10, 20, 30, 40),
        radius: 5.0,
        spread: 6.0,
        color: WHITE,
    }]);
    let glow = batch.instances[0];
    assert_eq!(glow.area, [4.0, 14.0, 42.0, 52.0]);
    assert_eq!(glow.params, [GLOW, 5.0, 6.0, 0.0]);
}

#[test]
fn a_gradient_keeps_three_colours_and_where_the_middle_one_is() {
    let at = |at, g| Stop {
        at,
        color: Rgba {
            r: 0,
            g,
            b: 0,
            a: 255,
        },
    };
    let batch = filled(&[Draw::Gradient {
        area: rect(0, 0, 100, 8),
        radius: 4.0,
        stops: vec![at(0.0, 10), at(0.25, 128), at(1.0, 255)],
    }]);
    let gradient = batch.instances[0];
    assert_eq!(gradient.params, [GRADIENT, 4.0, 0.0, 0.25]);
    assert!((gradient.color[1] - 10.0 / 255.0).abs() < 1e-6);
    assert!((gradient.color_b[1] - 128.0 / 255.0).abs() < 1e-6);
    assert!((gradient.color_c[1] - 1.0).abs() < 1e-6);
}

#[test]
fn a_gradient_of_two_colours_has_its_middle_at_the_end() {
    let at = |at| Stop { at, color: WHITE };
    let batch = filled(&[Draw::Gradient {
        area: rect(0, 0, 100, 8),
        radius: 4.0,
        stops: vec![at(0.0), at(1.0)],
    }]);
    assert!(batch.instances[0].params[3] > 0.99);
}

#[test]
fn nothing_is_drawn_for_what_has_no_size() {
    let batch = filled(&[
        Draw::RoundedRect {
            area: rect(0, 0, 0, 10),
            radius: 0.0,
            color: WHITE,
        },
        Draw::Gradient {
            area: rect(0, 0, 10, 0),
            radius: 0.0,
            stops: vec![],
        },
    ]);
    assert!(batch.instances.is_empty());
}

#[test]
fn text_is_one_glyph_instance_with_its_picture_uploaded_once() {
    let letters = letters();
    let mut glyphs = Glyphs::new(512);
    let mut batch = Batch::default();
    let list = vec![text(rect(0, 0, 100, 20), Align::Left, "Hola")];
    batch.fill(&list, &letters, &mut glyphs).expect("first");
    assert_eq!(batch.instances.len(), 1);
    assert_eq!(batch.uploads.len(), 1);
    let slot = batch.uploads[0].slot;
    assert_eq!(
        batch.instances[0].atlas[..2],
        [slot.x as f32, slot.y as f32]
    );
    assert_eq!(
        batch.uploads[0].coverage.len() as u32,
        slot.width * slot.height
    );
    batch.fill(&list, &letters, &mut glyphs).expect("again");
    assert!(batch.uploads.is_empty(), "the picture is already there");
    assert_eq!(
        batch.instances[0].atlas[..2],
        [slot.x as f32, slot.y as f32]
    );
}

#[test]
fn centred_text_has_the_same_room_on_both_sides() {
    let batch = filled(&[text(rect(100, 0, 300, 30), Align::Centre, "Centro")]);
    let line = batch.instances[0].area;
    let (left, right) = (line[0] - 100.0, 400.0 - (line[0] + line[2]));
    assert!((left - right).abs() <= 4.0, "{left} {right}");
}

#[test]
fn text_on_the_left_starts_at_the_left_of_its_box_and_sits_in_its_height() {
    let batch = filled(&[text(rect(40, 100, 300, 30), Align::Left, "Hola")]);
    let line = batch.instances[0].area;
    assert!(line[0] >= 38.0 && line[0] <= 44.0, "{line:?}");
    assert!(line[1] >= 100.0 && line[1] + line[3] <= 130.0, "{line:?}");
}

#[test]
fn an_icon_is_centred_in_its_box_by_what_it_draws() {
    let batch = filled(&[Draw::Icon {
        area: rect(100, 100, 44, 44),
        glyph: '\u{e13c}',
        size: 24.0,
        color: WHITE,
    }]);
    let icon = batch.instances[0].area;
    let (cx, cy) = (icon[0] + icon[2] / 2.0, icon[1] + icon[3] / 2.0);
    assert!(
        (cx - 122.0).abs() <= 1.0 && (cy - 122.0).abs() <= 1.0,
        "{icon:?}"
    );
}

#[test]
fn a_line_with_nothing_to_see_makes_no_instance() {
    let batch = filled(&[text(rect(0, 0, 100, 20), Align::Left, "   ")]);
    assert!(batch.instances.is_empty());
}

#[test]
fn a_full_atlas_is_emptied_and_the_list_still_gets_drawn() {
    let letters = letters();
    let mut glyphs = Glyphs::new(64);
    let mut batch = Batch::default();
    let lines = |words: [&str; 3]| -> Vec<Draw> {
        words
            .iter()
            .map(|w| text(rect(0, 0, 100, 20), Align::Left, w))
            .collect()
    };
    let first = lines(["uno 1", "uno 2", "uno 3"]);
    batch.fill(&first, &letters, &mut glyphs).expect("first");
    assert_eq!(batch.uploads.len(), 3);
    // A fourth row fits, a fifth does not: the third of these empties it.
    let second = lines(["dos 1", "dos 2", "dos 3"]);
    batch.fill(&second, &letters, &mut glyphs).expect("second");
    assert_eq!(batch.instances.len(), 3, "all of them are drawn");
    assert_eq!(batch.uploads.len(), 3, "and all of them are uploaded again");
}

#[test]
fn the_areas_cover_every_instance() {
    let batch = filled(&[Draw::RoundedRect {
        area: rect(3, 4, 10, 20),
        radius: 0.0,
        color: WHITE,
    }]);
    assert_eq!(batch.areas(), vec![rect(3, 4, 10, 20)]);
}
