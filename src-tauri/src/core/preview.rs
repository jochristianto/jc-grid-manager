//! The little "where will the window go" icons, shown in the tray menu and the shortcut editor.
//!
//! Each icon is a screen outline with filled rectangles on it. Placement icons are computed from
//! the geometry table itself, so they can't drift from what the action really does.

// Linux draws the menu icons inside the GNOME extension, so only tests rasterize them there.
#![cfg_attr(target_os = "linux", allow(dead_code))]

use crate::core::actions::Action;
use crate::core::geometry::{target_for_with, Rect, Tunables};

/// The drawable area inside the screen outline, in icon pixels. Landscape.
const SCREEN_W: u32 = 28;
const SCREEN_H: u32 = 20;

/// Width and height of the rendered icon. Square because Windows and Linux squash menu icons to
/// 16×16; the screen outline is centered inside it.
pub const ICON_SIZE: u32 = 32;
const OUTLINE_W: u32 = 2;
/// Top of the screen outline within the square icon.
const OUTLINE_TOP: u32 = (ICON_SIZE - SCREEN_H - 2 * OUTLINE_W) / 2;

/// RGBA colors, picked to read on both light and dark menus.
const OUTLINE: [u8; 4] = [128, 128, 128, 255];
const BACKGROUND: [u8; 4] = [128, 128, 128, 64];
const BLOCK: [u8; 4] = [59, 130, 246, 255];

/// `(x, y, width, height)` of a filled rectangle, relative to the screen area.
pub type Shape = (u32, u32, u32, u32);

const PLUS: [Shape; 2] = [(8, 8, 12, 4), (12, 4, 4, 12)];
const MINUS: [Shape; 1] = [(8, 8, 12, 4)];
/// An arrow doubling back: head on the left, tail hanging down on the right.
const UNDO: [Shape; 5] = [
    (6, 8, 2, 4),
    (8, 6, 2, 8),
    (10, 4, 2, 12),
    (12, 8, 10, 4),
    (18, 12, 4, 4),
];
const ARROW_RIGHT: [Shape; 4] = [(6, 8, 10, 4), (16, 4, 2, 12), (18, 6, 2, 8), (20, 8, 2, 4)];

/// The rectangles that make up `action`'s icon.
pub fn shapes(action: Action) -> Vec<Shape> {
    use Action::*;
    match action {
        Larger => PLUS.to_vec(),
        Smaller => MINUS.to_vec(),
        Restore => UNDO.to_vec(),
        NextDisplay => ARROW_RIGHT.to_vec(),
        PreviousDisplay => ARROW_RIGHT
            .iter()
            .map(|&(x, y, w, h)| (SCREEN_W - x - w, y, w, h))
            .collect(),
        _ => placement(action).map(to_shape).into_iter().collect(),
    }
}

/// Where `action` would put a sample window on an icon-sized screen.
fn placement(action: Action) -> Option<Rect> {
    let screen = Rect::new(0.0, 0.0, SCREEN_W.into(), SCREEN_H.into());
    // Center and Move to Edge keep the window's size, so they need one to start from. Maximize
    // Height keeps the horizontal position too: an off-center window sets it apart from the
    // centered columns.
    let window = match action {
        Action::MaximizeHeight => Rect::new(5.0, 5.0, 10.0, 10.0),
        _ => Rect::new(7.0, 5.0, 14.0, 10.0),
    };
    // The real 90% is indistinguishable from Maximize at this size.
    let tunables = Tunables {
        almost_maximize_factor: 0.7,
        ..Tunables::DEFAULT
    };
    target_for_with(action, 0, window, screen, &[], tunables)
}

/// Round the edges rather than the size, so neighboring slices meet exactly.
fn to_shape(r: Rect) -> Shape {
    let (x, y) = (r.x.round(), r.y.round());
    let (right, bottom) = ((r.x + r.w).round(), (r.y + r.h).round());
    (x as u32, y as u32, (right - x) as u32, (bottom - y) as u32)
}

/// `action`'s icon as `ICON_SIZE × ICON_SIZE` RGBA pixels.
pub fn render(action: Action) -> Vec<u8> {
    let mut pixels = vec![0; (ICON_SIZE * ICON_SIZE * 4) as usize];
    let mut fill = |(x, y, w, h): Shape, color: [u8; 4]| {
        for row in y..y + h {
            for col in x..x + w {
                let i = ((row * ICON_SIZE + col) * 4) as usize;
                pixels[i..i + 4].copy_from_slice(&color);
            }
        }
    };
    let top = OUTLINE_TOP + OUTLINE_W;
    fill((0, OUTLINE_TOP, ICON_SIZE, SCREEN_H + 2 * OUTLINE_W), OUTLINE);
    fill((OUTLINE_W, top, SCREEN_W, SCREEN_H), BACKGROUND);
    for (x, y, w, h) in shapes(action) {
        fill((x + OUTLINE_W, y + top, w, h), BLOCK);
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_an_icon_that_fits_the_screen() {
        for action in Action::ALL {
            let shapes = shapes(action);
            assert!(!shapes.is_empty(), "{action:?} has no icon");
            for (x, y, w, h) in shapes {
                assert!(w > 0 && h > 0, "{action:?} has an empty shape");
                assert!(x + w <= SCREEN_W && y + h <= SCREEN_H, "{action:?} overflows");
            }
        }
    }

    #[test]
    fn no_two_actions_share_an_icon() {
        for (i, &a) in Action::ALL.iter().enumerate() {
            for &b in &Action::ALL[i + 1..] {
                assert_ne!(shapes(a), shapes(b), "{a:?} and {b:?} look identical");
            }
        }
    }

    #[test]
    fn placement_icons_follow_the_geometry() {
        assert_eq!(shapes(Action::LeftHalf), vec![(0, 0, 14, 20)]);
        assert_eq!(shapes(Action::BottomRight), vec![(14, 10, 14, 10)]);
        // Thirds meet edge to edge despite 28 not dividing by three.
        assert_eq!(shapes(Action::FirstThird), vec![(0, 0, 9, 20)]);
        assert_eq!(shapes(Action::CenterThird), vec![(9, 0, 10, 20)]);
        assert_eq!(shapes(Action::LastThird), vec![(19, 0, 9, 20)]);
    }

    #[test]
    fn render_fills_a_square_rgba_buffer() {
        let pixels = render(Action::LeftHalf);
        assert_eq!(pixels.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        let at = |x: u32, y: u32| {
            let i = ((y * ICON_SIZE + x) * 4) as usize;
            <[u8; 4]>::try_from(&pixels[i..i + 4]).unwrap()
        };
        assert_eq!(at(0, 0), [0, 0, 0, 0]); // transparent margin above the screen
        assert_eq!(at(0, 16), OUTLINE);
        assert_eq!(at(8, 16), BLOCK); // left half filled
        assert_eq!(at(24, 16), BACKGROUND); // right half empty
    }
}
