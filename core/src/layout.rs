//! Where the board and the mod's line go on the screen, whatever its size.
//!
//! The game draws its interface in a space of its own (3840 x 2160 as an Xbox Series X) that is
//! then fitted to the player's screen, so nothing here is a fixed number of pixels: every place
//! and size is a share of that space. The same picture comes out at 720p and at 4K.

use crate::render::{BOARD, PANEL_H, PROMPT_BUTTON_X, PROMPT_H, PROMPT_MIDDLE_Y, PROMPT_W};

/// Between the board and a clock, in the board's own pixels.
pub const CLOCK_GAP: f32 = 10.0;
/// Kept clear above and below the board and its clocks, as a share of the screen's height.
pub const VERTICAL_MARGIN: f32 = 0.025;

/// Which side of the screen the board is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Centre,
    Right,
}

/// Where the board goes in a screen, and how large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The board's top-left corner.
    pub x: f32,
    pub y: f32,
    /// Screen pixels for one of the board's own.
    pub scale: f32,
}

impl Layout {
    /// The board in a screen `ui_w` x `ui_h`: on `side`, `width_percent` of the screen wide (less
    /// if the clocks above and below wouldn't fit the height), `margin` thousandths of the
    /// screen's width from its edge, centred top to bottom with its clocks.
    pub fn placed(ui_w: f32, ui_h: f32, side: Side, width_percent: f32, margin: f32) -> Layout {
        let clock = PANEL_H as f32 + CLOCK_GAP;
        let tall = BOARD as f32 + 2.0 * clock;
        let scale = (ui_w * width_percent / 100.0 / BOARD as f32).min(ui_h * (1.0 - 2.0 * VERTICAL_MARGIN) / tall);
        let wide = BOARD as f32 * scale;
        // On a narrow screen the margin gives way before the board leaves the screen.
        let margin = (ui_w * margin / 1000.0).min((ui_w - wide).max(0.0));
        let x = match side {
            Side::Left => margin,
            Side::Centre => (ui_w - wide) / 2.0,
            Side::Right => ui_w - margin - wide,
        };
        Layout { x, y: (ui_h - tall * scale) / 2.0 + clock * scale, scale }
    }
}

/// The game's own list of what the buttons do, at the bottom right, as measured on a picture of
/// the game 3840 x 2160: the buttons' middles this far from the right edge, the first of the
/// game's own lines this far down, the lines this far apart. The game sizes its interface by the
/// screen's height and hangs this list from the right edge.
const LIST_TALL: f32 = 2160.0;
const LIST_BUTTON_FROM_RIGHT: f32 = 107.5;
const LIST_FIRST_Y: f32 = 1833.84;
const LIST_STEP_Y: f32 = 103.68;

/// Where the mod's line ([`crate::render::prompt`]) goes in a screen `ui_w` x `ui_h`, one line
/// above the game's own: left, top, width, height.
pub fn prompt(ui_w: f32, ui_h: f32) -> (f32, f32, f32, f32) {
    let scale = ui_h / LIST_TALL;
    (
        ui_w - (LIST_BUTTON_FROM_RIGHT + PROMPT_BUTTON_X) * scale,
        (LIST_FIRST_Y - LIST_STEP_Y - PROMPT_MIDDLE_Y) * scale,
        PROMPT_W as f32 * scale,
        PROMPT_H as f32 * scale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREENS_16_9: [(f32, f32); 5] = [(1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1440.0), (3840.0, 2160.0), (7680.0, 4320.0)];
    /// 4:3, 5:4, 16:10, 16:9, 21:9, 32:9.
    const SHAPES: [(f32, f32); 6] = [(1024.0, 768.0), (1280.0, 1024.0), (1920.0, 1200.0), (1920.0, 1080.0), (3440.0, 1440.0), (5120.0, 1440.0)];

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn the_board_takes_the_same_share_of_the_screen_at_every_resolution() {
        for side in [Side::Left, Side::Centre, Side::Right] {
            let at_4k = Layout::placed(3840.0, 2160.0, side, 36.0, 20.0);
            for (w, h) in SCREENS_16_9 {
                let here = Layout::placed(w, h, side, 36.0, 20.0);
                assert!(close(here.x / w, at_4k.x / 3840.0), "{w} x {h}: left");
                assert!(close(here.y / h, at_4k.y / 2160.0), "{w} x {h}: top");
                assert!(close(here.scale * BOARD as f32 / w, at_4k.scale * BOARD as f32 / 3840.0), "{w} x {h}: width");
            }
        }
        // And that share is what was asked for: 36 % of the width, 2 % from the right edge.
        let at_1080 = Layout::placed(1920.0, 1080.0, Side::Right, 36.0, 20.0);
        assert!(close(at_1080.scale * BOARD as f32 / 1920.0, 0.36));
        assert!(close((1920.0 - at_1080.x - at_1080.scale * BOARD as f32) / 1920.0, 0.02));
    }

    #[test]
    fn the_board_and_its_clocks_fit_a_screen_of_any_shape() {
        for (w, h) in SHAPES {
            for side in [Side::Left, Side::Centre, Side::Right] {
                for (percent, margin) in [(20.0, 0.0), (36.0, 20.0), (45.0, 150.0)] {
                    let b = Layout::placed(w, h, side, percent, margin);
                    let clock = (PANEL_H as f32 + CLOCK_GAP) * b.scale;
                    let what = format!("{w} x {h}, {side:?}, {percent} %, margin {margin}");
                    assert!(b.scale > 0.0, "{what}");
                    assert!(b.x >= -0.01 && b.x + BOARD as f32 * b.scale <= w + 0.01, "{what}: sideways");
                    assert!(b.y - clock >= h * VERTICAL_MARGIN - 0.01, "{what}: top");
                    assert!(b.y + BOARD as f32 * b.scale + clock <= h * (1.0 - VERTICAL_MARGIN) + 0.01, "{what}: bottom");
                }
            }
        }
    }

    #[test]
    fn the_line_sits_where_it_was_measured_and_keeps_its_share_at_every_resolution() {
        // As measured on the game's picture: the button's middle at 97.2 % of the width, the
        // line's middle one line above the game's first, at 80.1 % of the height.
        let (x, y, w, h) = prompt(3840.0, 2160.0);
        assert!(close((x + PROMPT_BUTTON_X) / 3840.0, 0.972));
        assert!(close((y + PROMPT_MIDDLE_Y) / 2160.0, 0.801));
        assert_eq!((w, h), (PROMPT_W as f32, PROMPT_H as f32));
        for (sw, sh) in SCREENS_16_9 {
            let (px, py, pw, ph) = prompt(sw, sh);
            assert!(close(px / sw, x / 3840.0) && close(py / sh, y / 2160.0), "{sw} x {sh}: place");
            assert!(close(pw / sw, w / 3840.0) && close(ph / sh, h / 2160.0), "{sw} x {sh}: size");
        }
        // On a screen of another shape it stays whole, and by the right edge.
        for (sw, sh) in SHAPES {
            let (px, py, pw, ph) = prompt(sw, sh);
            assert!(px >= 0.0 && px + pw <= sw && py >= 0.0 && py + ph <= sh, "{sw} x {sh}");
            assert!(close((sw - px - pw) / sh, (3840.0 - x - w) / 2160.0), "{sw} x {sh}: from the right edge");
        }
    }
}
