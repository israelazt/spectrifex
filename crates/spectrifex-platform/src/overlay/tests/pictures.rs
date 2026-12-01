//! What the overlay does on a real card: where it draws, where it leaves the
//! picture behind alone, and what it paints a shape and a letter with.

use super::*;

const BEHIND: [f32; 4] = [0.2, 0.2, 0.2, 1.0];

fn channels(pixel: [u8; 4]) -> [i32; 3] {
    [
        i32::from(pixel[2]),
        i32::from(pixel[1]),
        i32::from(pixel[0]),
    ]
}

fn near(pixel: [u8; 4], rgb: [i32; 3], tolerance: i32) -> bool {
    channels(pixel)
        .iter()
        .zip(rgb)
        .all(|(a, b)| (a - b).abs() <= tolerance)
}

fn drawn(list: DrawList) -> (Screen, Pixels) {
    let screen = Screen::new((400, 160));
    screen.fill(BEHIND);
    let mut overlay = screen.overlay();
    overlay.set(list);
    overlay.put_over(&screen.target).expect("it draws");
    let pixels = screen.read();
    png::save(&pixels, "sample.png");
    (screen, pixels)
}

#[test]
#[ignore = "needs a graphics card"]
fn what_the_list_covers_is_painted_and_the_rest_is_left_as_it_was() {
    let (_screen, pixels) = drawn(sample());
    let behind = [51, 51, 51];
    assert!(
        near(pixels.at(390, 150), behind, 1),
        "{:?}",
        pixels.at(390, 150)
    );
    assert!(near(pixels.at(2, 2), behind, 1));
    // Inside the card, away from everything on it: the card's colour over the grey.
    let card = pixels.at(300, 30);
    assert!(near(card, [29, 30, 30], 3), "{card:?}");
}

#[test]
#[ignore = "needs a graphics card"]
fn the_corners_of_a_rounded_shape_let_what_is_behind_through() {
    let (_screen, pixels) = drawn(sample());
    assert!(
        near(pixels.at(20, 20), [51, 51, 51], 3),
        "{:?}",
        pixels.at(20, 20)
    );
    assert!(
        near(pixels.at(170, 92), [0, 242, 170], 2),
        "{:?}",
        pixels.at(170, 92)
    );
}

#[test]
#[ignore = "needs a graphics card"]
fn a_gradient_goes_from_its_first_colour_to_its_last() {
    let (_screen, pixels) = drawn(sample());
    let start = pixels.at(46, 44);
    let end = pixels.at(154, 44);
    let middle = pixels.at(100, 44);
    assert!(start[1] > 200 && start[2] < 60, "{start:?}");
    assert!(middle[2] > 150, "pale in the middle: {middle:?}");
    assert!(end[2] > 60 && end[0] > 200, "cyan at the end: {end:?}");
}

#[test]
#[ignore = "needs a graphics card"]
fn text_and_icons_leave_pixels_of_their_colour() {
    let (_screen, pixels) = drawn(sample());
    let count = |from: (u32, u32), to: (u32, u32), rgb: [i32; 3], tolerance| {
        (from.1..to.1)
            .flat_map(|y| (from.0..to.0).map(move |x| (x, y)))
            .filter(|&(x, y)| near(pixels.at(x, y), rgb, tolerance))
            .count()
    };
    let numbers = count((40, 70), (140, 100), [0, 242, 170], 40);
    assert!(numbers > 40, "pixels of the numbers: {numbers}");
    let speed = count((200, 70), (320, 100), [255, 255, 255], 60);
    assert!(speed > 15, "pixels of the speed: {speed}");
    let triangle = count((158, 78), (186, 106), [0, 0, 0], 40);
    assert!(
        triangle > 60,
        "pixels of the icon over the circle: {triangle}"
    );
}

#[test]
#[ignore = "needs a graphics card"]
fn an_empty_list_leaves_the_picture_alone() {
    let screen = Screen::new((100, 100));
    screen.fill(BEHIND);
    let mut overlay = screen.overlay();
    overlay.set(Vec::new());
    overlay.put_over(&screen.target).expect("it draws");
    assert!(near(screen.read().at(50, 50), [51, 51, 51], 1));
}

#[test]
#[ignore = "needs a graphics card"]
fn a_new_list_replaces_the_old_one() {
    let screen = Screen::new((400, 160));
    screen.fill(BEHIND);
    let mut overlay = screen.overlay();
    overlay.set(sample());
    overlay.put_over(&screen.target).expect("first");
    screen.fill(BEHIND);
    overlay.set(vec![Draw::RoundedRect {
        area: rect(0, 0, 50, 50),
        radius: 0.0,
        color: rgba(255, 0, 0, 255),
    }]);
    overlay.put_over(&screen.target).expect("second");
    let pixels = screen.read();
    assert!(near(pixels.at(25, 25), [255, 0, 0], 1));
    assert!(
        near(pixels.at(300, 30), [51, 51, 51], 1),
        "the old card is gone"
    );
}

#[test]
#[ignore = "needs a graphics card"]
fn a_window_that_changes_size_gets_its_overlay_again() {
    let small = Screen::new((200, 100));
    small.fill(BEHIND);
    let mut overlay = small.overlay();
    overlay.set(sample());
    overlay.put_over(&small.target).expect("small");
    let large = small.another((400, 160));
    large.fill(BEHIND);
    overlay.resized();
    overlay.put_over(&large.target).expect("large");
    assert!(near(large.read().at(300, 30), [29, 30, 30], 3));
}
