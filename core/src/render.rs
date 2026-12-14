//! The pictures the board is made of: RGBA pixels the game can show as textures.
//!
//! Nothing is redrawn during a game. The empty board, each piece, each mark (cursor, selection,
//! ...) and each clock digit is one small picture made once; the game lays them over one another
//! at the right places. `compose` (tests only) does the same laying-over to check the result.

use alloc::vec::Vec;

use crate::chess::{is_white, kind, BISHOP, KING, KNIGHT, PAWN, QUEEN, ROOK};

/// The side of one square, in pixels. Pieces and marks are pictures of this size.
pub const SQUARE: usize = 72;
/// The frame around the 8 x 8 squares.
pub const BORDER: usize = 12;
/// The side of the board's picture.
pub const BOARD: usize = BORDER * 2 + SQUARE * 8;
/// A clock digit's picture.
pub const GLYPH_W: usize = 30;
pub const GLYPH_H: usize = 42;
/// The plate behind a clock.
pub const PANEL_W: usize = 196;
pub const PANEL_H: usize = 62;

/// The mod's line for the game's list of what the buttons do ([`prompt`]), and where in it the
/// line's middle and the button's middle are.
pub const PROMPT_W: usize = 240;
pub const PROMPT_H: usize = 80;
pub const PROMPT_MIDDLE_Y: f32 = 43.0;
pub const PROMPT_BUTTON_X: f32 = 205.0;

type Rgba = [u8; 4];

const FRAME: Rgba = [48, 34, 26, 255];
const LIGHT: Rgba = [240, 217, 181, 255];
const DARK: Rgba = [181, 136, 99, 255];
const WHITE_FILL: Rgba = [250, 250, 244, 255];
const BLACK_FILL: Rgba = [52, 52, 56, 255];
const OUTLINE: Rgba = [12, 12, 14, 255];
const CURSOR: Rgba = [30, 150, 255, 255];
const SELECTED: Rgba = [60, 200, 90, 255];
const TARGET: Rgba = [30, 120, 60, 215];
const LAST_MOVE: Rgba = [235, 200, 40, 255];
const CHECK: Rgba = [230, 50, 40, 255];
const PANEL: Rgba = [20, 20, 24, 215];
const PANEL_ACTIVE: Rgba = [28, 92, 48, 235];
const PANEL_EDGE: Rgba = [240, 240, 240, 255];
const GLYPH: Rgba = [255, 255, 255, 255];
const PLATE: Rgba = [226, 232, 240, 255];
const CLEAR: Rgba = [0, 0, 0, 0];

/// Each piece on a 16 x 16 grid, drawn four pixels to a cell.
const ART: usize = 16;
const CELL: usize = 4;

#[rustfmt::skip]
const PAWN_ART: [&[u8; ART]; ART] = [
    b"................",
    b"................",
    b"......####......",
    b".....######.....",
    b".....######.....",
    b"......####......",
    b".....######.....",
    b"......####......",
    b"......####......",
    b".....######.....",
    b"....########....",
    b"....########....",
    b"...##########...",
    b"...##########...",
    b"................",
    b"................",
];

#[rustfmt::skip]
const ROOK_ART: [&[u8; ART]; ART] = [
    b"................",
    b"................",
    b"...##.####.##...",
    b"...##.####.##...",
    b"...##########...",
    b"....########....",
    b"....########....",
    b"....########....",
    b"....########....",
    b"....########....",
    b"....########....",
    b"...##########...",
    b"..############..",
    b"..############..",
    b"................",
    b"................",
];

#[rustfmt::skip]
const KNIGHT_ART: [&[u8; ART]; ART] = [
    b"................",
    b"......#.##......",
    b".....######.....",
    b"....########....",
    b"...###.######...",
    b"..############..",
    b"..#####.######..",
    b"..###...######..",
    b"...#...######...",
    b"......#######...",
    b".....#######....",
    b"....########....",
    b"...##########...",
    b"..############..",
    b"................",
    b"................",
];

#[rustfmt::skip]
const BISHOP_ART: [&[u8; ART]; ART] = [
    b".......##.......",
    b"......####......",
    b".....###.##.....",
    b".....##.###.....",
    b"....###.####....",
    b"....########....",
    b"....########....",
    b".....######.....",
    b"......####......",
    b"......####......",
    b".....######.....",
    b"....########....",
    b"...##########...",
    b"..############..",
    b"................",
    b"................",
];

#[rustfmt::skip]
const QUEEN_ART: [&[u8; ART]; ART] = [
    b"................",
    b".#..#..##..#..#.",
    b".#..#..##..#..#.",
    b".##.##.##.##.##.",
    b".##.##.##.##.##.",
    b".##############.",
    b"..############..",
    b"..############..",
    b"...##########...",
    b"...##########...",
    b"....########....",
    b"....########....",
    b"...##########...",
    b"..############..",
    b"................",
    b"................",
];

#[rustfmt::skip]
const KING_ART: [&[u8; ART]; ART] = [
    b".......##.......",
    b".....######.....",
    b".......##.......",
    b"...##..##..##...",
    b"..####.##.####..",
    b"..############..",
    b"..############..",
    b"..############..",
    b"...##########...",
    b"....########....",
    b"....########....",
    b"...##########...",
    b"..############..",
    b"..############..",
    b"................",
    b"................",
];

fn art_of(piece_kind: u8) -> Option<&'static [&'static [u8; ART]; ART]> {
    match piece_kind {
        PAWN => Some(&PAWN_ART),
        KNIGHT => Some(&KNIGHT_ART),
        BISHOP => Some(&BISHOP_ART),
        ROOK => Some(&ROOK_ART),
        QUEEN => Some(&QUEEN_ART),
        KING => Some(&KING_ART),
        _ => None,
    }
}

/// The digits 0 to 9 and the colon, five cells by seven.
#[rustfmt::skip]
const DIGITS: [[&[u8; 5]; 7]; 11] = [
    [b".###.", b"#...#", b"#..##", b"#.#.#", b"##..#", b"#...#", b".###."],
    [b"..#..", b".##..", b"..#..", b"..#..", b"..#..", b"..#..", b".###."],
    [b".###.", b"#...#", b"....#", b"...#.", b"..#..", b".#...", b"#####"],
    [b".###.", b"#...#", b"....#", b"..##.", b"....#", b"#...#", b".###."],
    [b"...#.", b"..##.", b".#.#.", b"#..#.", b"#####", b"...#.", b"...#."],
    [b"#####", b"#....", b"####.", b"....#", b"....#", b"#...#", b".###."],
    [b".###.", b"#....", b"####.", b"#...#", b"#...#", b"#...#", b".###."],
    [b"#####", b"....#", b"...#.", b"..#..", b"..#..", b"..#..", b"..#.."],
    [b".###.", b"#...#", b"#...#", b".###.", b"#...#", b"#...#", b".###."],
    [b".###.", b"#...#", b"#...#", b".####", b"....#", b"....#", b".###."],
    [b".....", b"..#..", b"..#..", b".....", b"..#..", b"..#..", b"....."],
];

/// A mark laid over one square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Where the player's cursor is: a frame along the square's edge.
    Cursor,
    /// The piece the player picked up.
    Selected,
    /// An empty square the picked-up piece can go to.
    Target,
    /// A piece the picked-up piece can take.
    Capture,
    /// A square the last move left or reached.
    LastMove,
    /// The king in check.
    Check,
}

impl Mark {
    pub const ALL: [Mark; 6] = [Mark::Cursor, Mark::Selected, Mark::Target, Mark::Capture, Mark::LastMove, Mark::Check];
}

/// A picture being drawn: its pixels and width.
struct Canvas<'a> {
    px: &'a mut [u8],
    width: usize,
}

impl Canvas<'_> {
    fn new(px: &mut [u8], width: usize, height: usize, ground: Rgba) -> Canvas<'_> {
        assert!(px.len() >= width * height * 4, "the picture needs {} bytes", width * height * 4);
        let mut c = Canvas { px, width };
        c.fill(0, 0, width, height, ground);
        c
    }

    fn put(&mut self, x: usize, y: usize, c: Rgba) {
        let i = (y * self.width + x) * 4;
        self.px[i..i + 4].copy_from_slice(&c);
    }

    fn fill(&mut self, x0: usize, y0: usize, w: usize, h: usize, c: Rgba) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                self.put(x, y, c);
            }
        }
    }

    /// The edge of a `w` x `h` box whose corner is `inset` pixels in, `thick` pixels wide.
    fn ring(&mut self, inset: usize, w: usize, h: usize, thick: usize, c: Rgba) {
        let (w, h) = (w - 2 * inset, h - 2 * inset);
        self.fill(inset, inset, w, thick, c);
        self.fill(inset, inset + h - thick, w, thick, c);
        self.fill(inset, inset, thick, h, c);
        self.fill(inset + w - thick, inset, thick, h, c);
    }
}

/// The top-left pixel of `sq` in the board's picture.
pub fn square_origin(sq: u8, white_at_bottom: bool) -> (usize, usize) {
    let (file, rank) = ((sq % 8) as usize, (sq / 8) as usize);
    let (col, row) = if white_at_bottom { (file, 7 - rank) } else { (7 - file, rank) };
    (BORDER + col * SQUARE, BORDER + row * SQUARE)
}

/// The empty board, [`BOARD`] pixels a side. It looks the same from both sides.
pub fn board(out: &mut [u8]) {
    let mut c = Canvas::new(out, BOARD, BOARD, FRAME);
    for sq in 0..64u8 {
        let (x, y) = square_origin(sq, true);
        let light = (sq % 8 + sq / 8) % 2 == 1;
        c.fill(x, y, SQUARE, SQUARE, if light { LIGHT } else { DARK });
    }
}

/// One piece on a see-through ground, [`SQUARE`] pixels a side.
pub fn piece(piece: u8, out: &mut [u8]) {
    let mut c = Canvas::new(out, SQUARE, SQUARE, CLEAR);
    let Some(art) = art_of(kind(piece)) else { return };
    let body = if is_white(piece) { WHITE_FILL } else { BLACK_FILL };
    let filled = |col: i32, row: i32| {
        (0..ART as i32).contains(&col) && (0..ART as i32).contains(&row) && art[row as usize][col as usize] == b'#'
    };
    let inset = ((SQUARE - ART * CELL) / 2) as i32;
    // One cell beyond the grid on each side, for the outline of art that touches its edge.
    for row in -1..=ART as i32 {
        for col in -1..=ART as i32 {
            let colour = if filled(col, row) {
                body
            } else if (-1..=1).any(|dr| (-1..=1).any(|dc| filled(col + dc, row + dr))) {
                OUTLINE
            } else {
                continue;
            };
            let (x, y) = (inset + col * CELL as i32, inset + row * CELL as i32);
            c.fill(x as usize, y as usize, CELL, CELL, colour);
        }
    }
}

/// One mark on a see-through ground, [`SQUARE`] pixels a side. The marks keep out of each other's
/// way, so two on the same square both show.
pub fn mark(mark: Mark, out: &mut [u8]) {
    let mut c = Canvas::new(out, SQUARE, SQUARE, CLEAR);
    match mark {
        Mark::Cursor => {
            c.ring(0, SQUARE, SQUARE, 6, CURSOR);
            // A thin dark line inside, so the frame shows on light and dark squares alike.
            c.ring(6, SQUARE, SQUARE, 1, OUTLINE);
        }
        Mark::Selected => c.ring(7, SQUARE, SQUARE, 5, SELECTED),
        Mark::LastMove => c.ring(7, SQUARE, SQUARE, 3, LAST_MOVE),
        Mark::Check => c.ring(10, SQUARE, SQUARE, 4, CHECK),
        Mark::Target => {
            let (centre, radius) = ((SQUARE / 2) as i32, 11i32);
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx * dx + dy * dy <= radius * radius {
                        c.put((centre + dx) as usize, (centre + dy) as usize, TARGET);
                    }
                }
            }
        }
        Mark::Capture => {
            // A triangle in each corner, clear of the piece in the middle.
            let size = 18usize;
            for i in 0..size {
                for j in 0..size - i {
                    let (far_x, far_y) = (SQUARE - 1 - 7 - j, SQUARE - 1 - 7 - i);
                    c.put(7 + j, 7 + i, TARGET);
                    c.put(far_x, 7 + i, TARGET);
                    c.put(7 + j, far_y, TARGET);
                    c.put(far_x, far_y, TARGET);
                }
            }
        }
    }
}

/// A clock digit (`b'0'..=b'9'`) or `b':'`, white on a see-through ground, [`GLYPH_W`] x
/// [`GLYPH_H`]. Anything else leaves the picture empty.
pub fn glyph(character: u8, out: &mut [u8]) {
    let mut c = Canvas::new(out, GLYPH_W, GLYPH_H, CLEAR);
    let index = match character {
        b'0'..=b'9' => (character - b'0') as usize,
        b':' => 10,
        _ => return,
    };
    let cell = GLYPH_W / 5;
    for (row, line) in DIGITS[index].iter().enumerate() {
        for (col, &dot) in line.iter().enumerate() {
            if dot == b'#' {
                c.fill(col * cell, row * cell, cell, cell, GLYPH);
            }
        }
    }
}

/// The plate a choice is shown on (what a pawn becomes), [`SQUARE`] pixels a side: it hides what
/// is on the board under it.
pub fn plate(out: &mut [u8]) {
    let mut c = Canvas::new(out, SQUARE, SQUARE, PLATE);
    c.ring(0, SQUARE, SQUARE, 3, OUTLINE);
}

/// The plate behind a clock, [`PANEL_W`] x [`PANEL_H`]: green with a light edge for the side
/// whose clock is running.
pub fn panel(running: bool, out: &mut [u8]) {
    let mut c = Canvas::new(out, PANEL_W, PANEL_H, if running { PANEL_ACTIVE } else { PANEL });
    if running {
        c.ring(0, PANEL_W, PANEL_H, 3, PANEL_EDGE);
    }
}

/// A line drawn with a round pen, or (`square`, upright or level only) with a flat one.
#[derive(Clone, Copy)]
struct Stroke {
    a: (f32, f32),
    b: (f32, f32),
    square: bool,
}

impl Stroke {
    /// Whether (`x`, `y`) is within `radius` of the line.
    fn covers(&self, x: f32, y: f32, radius: f32) -> bool {
        let (a, b) = (self.a, self.b);
        if self.square {
            return x >= a.0.min(b.0) - radius && x <= a.0.max(b.0) + radius && y >= a.1.min(b.1) - radius && y <= a.1.max(b.1) + radius;
        }
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length2 = dx * dx + dy * dy;
        let along = if length2 > 0.0 { (((x - a.0) * dx + (y - a.1) * dy) / length2).clamp(0.0, 1.0) } else { 0.0 };
        let (nx, ny) = (x - a.0 - along * dx, y - a.1 - along * dy);
        nx * nx + ny * ny <= radius * radius
    }
}

/// A sixteenth of a turn at a time, from "right" by way of "down": where a point of a circle is.
const TURN: [(f32, f32); 16] = [
    (1.0, 0.0),
    (0.924, 0.383),
    (0.707, 0.707),
    (0.383, 0.924),
    (0.0, 1.0),
    (-0.383, 0.924),
    (-0.707, 0.707),
    (-0.924, 0.383),
    (-1.0, 0.0),
    (-0.924, -0.383),
    (-0.707, -0.707),
    (-0.383, -0.924),
    (0.0, -1.0),
    (0.383, -0.924),
    (0.707, -0.707),
    (0.924, -0.383),
];

/// Draws strokes one after the other.
#[derive(Default)]
struct Pen {
    strokes: Vec<Stroke>,
    at: Option<(f32, f32)>,
}

impl Pen {
    fn lift(&mut self) {
        self.at = None;
    }

    fn to(&mut self, x: f32, y: f32) {
        if let Some(a) = self.at {
            self.strokes.push(Stroke { a, b: (x, y), square: false });
        }
        self.at = Some((x, y));
    }

    /// Part of a circle, from one sixteenth of a turn to another (counted as in [`TURN`]; a
    /// smaller `to` goes the other way round).
    fn arc(&mut self, cx: f32, cy: f32, r: f32, from: i32, to: i32) {
        let step = if to >= from { 1 } else { -1 };
        let mut k = from;
        loop {
            let (c, s) = TURN[k.rem_euclid(16) as usize];
            self.to(cx + r * c, cy + r * s);
            if k == to {
                break;
            }
            k += step;
        }
    }

    /// An upright or level bar with flat ends.
    fn bar(&mut self, ax: f32, ay: f32, bx: f32, by: f32) {
        self.strokes.push(Stroke { a: (ax, ay), b: (bx, by), square: true });
        self.at = None;
    }
}

/// The letters of the line: narrow capitals. Along the middle of their strokes they are
/// [`LETTER_W`] wide and [`LETTER_H`] tall, the strokes [`LETTER_PEN`] thick from that middle.
const LETTER_W: f32 = 13.0;
const LETTER_H: f32 = 35.0;
const LETTER_PEN: f32 = 3.0;
const LETTER_STEP: f32 = 24.0;
const LETTER_EDGE: f32 = 2.5;

/// Draws one letter with its top-left corner (along the middle of its strokes) at (`x`, `y`).
/// `C`, `E`, `H`, `S`, and `e` for an E with an acute accent; anything else is a gap.
fn letter(pen: &mut Pen, character: u8, x: f32, y: f32) {
    let (w, h, r) = (LETTER_W, LETTER_H, LETTER_W / 2.0);
    match character {
        b'H' => {
            pen.bar(x, y, x, y + h);
            pen.bar(x + w, y, x + w, y + h);
            pen.bar(x, y + h / 2.0, x + w, y + h / 2.0);
        }
        b'E' | b'e' => {
            pen.bar(x, y, x, y + h);
            pen.bar(x, y, x + w, y);
            pen.bar(x, y + h, x + w, y + h);
            pen.bar(x, y + h / 2.0, x + w - 2.0, y + h / 2.0);
            if character == b'e' {
                pen.to(x + 3.5, y - 10.0);
                pen.to(x + 10.0, y - 14.5);
                pen.lift();
            }
        }
        b'C' => {
            pen.bar(x + w, y + r + 1.0, x + w, y + r + 1.5);
            pen.arc(x + r, y + r, r, 16, 8);
            pen.arc(x + r, y + h - r, r, 8, 0);
            pen.bar(x + w, y + h - r - 1.5, x + w, y + h - r - 1.0);
        }
        b'S' => {
            pen.bar(x + w, y + r + 0.5, x + w, y + r + 1.0);
            pen.arc(x + r, y + r, r, 16, 8);
            pen.arc(x + r, y + h / 2.0 - r, r, 8, 4);
            pen.arc(x + r, y + h / 2.0 + r, r, 12, 16);
            pen.arc(x + r, y + h - r, r, 0, 8);
            pen.bar(x, y + h - r - 1.0, x, y + h - r - 0.5);
        }
        _ => {}
    }
}

/// The mod's own line for the game's list of what the buttons do, [`PROMPT_W`] x [`PROMPT_H`]:
/// `word` in white capitals edged in black, its end towards the button, then a round button
/// showing the D-pad with its right arm lit. Made to sit over the game's own lines and look like
/// them. The letters there are: see [`letter`].
pub fn prompt(word: &[u8], out: &mut [u8]) {
    const WHITE: Rgba = [255, 255, 255, 255];
    let (cx, cy) = (PROMPT_BUTTON_X, PROMPT_MIDDLE_Y);
    let ring = 27.0;
    let mut text = Pen::default();
    // From the last letter back: the word ends a little before the button.
    let mut x = cx - ring - 21.0 - LETTER_PEN - LETTER_W;
    for &character in word.iter().rev() {
        letter(&mut text, character, x, cy - LETTER_H / 2.0);
        x -= LETTER_STEP;
    }
    let mut round = Pen::default();
    round.arc(cx, cy, ring, 0, 16);
    let mut cross = Pen::default();
    cross.bar(cx - 13.0, cy, cx + 13.0, cy);
    cross.bar(cx, cy - 13.0, cx, cy + 13.0);
    let mut arm = Pen::default();
    arm.bar(cx + 5.0, cy, cx + 13.0, cy);
    let disc = alloc::vec![Stroke { a: (cx, cy), b: (cx, cy), square: false }];
    // Laid one over the other, in this order.
    let shapes: [(&[Stroke], f32, Rgba); 7] = [
        (&text.strokes, LETTER_PEN + LETTER_EDGE, OUTLINE),
        (&disc, ring, [16, 16, 20, 170]),
        (&round.strokes, 1.8, WHITE),
        (&cross.strokes, 6.0, OUTLINE),
        (&cross.strokes, 4.5, [72, 76, 84, 255]),
        (&arm.strokes, 4.5, WHITE),
        (&text.strokes, LETTER_PEN, WHITE),
    ];
    assert!(out.len() >= PROMPT_W * PROMPT_H * 4, "the picture needs {} bytes", PROMPT_W * PROMPT_H * 4);
    // Each pixel looked at in nine places, so that edges come out smooth.
    const FINE: usize = 3;
    for py in 0..PROMPT_H {
        for px in 0..PROMPT_W {
            // Colour times cover, and cover.
            let mut sum = [0.0f32; 4];
            for (strokes, radius, colour) in shapes {
                // Nothing of this shape is near: most pixels of most shapes.
                let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                if !strokes.iter().any(|s| s.covers(fx, fy, radius + 1.0)) {
                    continue;
                }
                let mut hits = 0;
                for sy in 0..FINE {
                    for sx in 0..FINE {
                        let x = px as f32 + (sx as f32 + 0.5) / FINE as f32;
                        let y = py as f32 + (sy as f32 + 0.5) / FINE as f32;
                        hits += strokes.iter().any(|s| s.covers(x, y, radius)) as usize;
                    }
                }
                let cover = hits as f32 / (FINE * FINE) as f32 * colour[3] as f32 / 255.0;
                for i in 0..3 {
                    sum[i] = colour[i] as f32 * cover + sum[i] * (1.0 - cover);
                }
                sum[3] = cover + sum[3] * (1.0 - cover);
            }
            let i = (py * PROMPT_W + px) * 4;
            let cover = sum[3];
            for c in 0..3 {
                out[i + c] = if cover > 0.0 { (sum[c] / cover + 0.5) as u8 } else { 0 };
            }
            out[i + 3] = (cover * 255.0 + 0.5) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chess::{Move, Position, BLACK, EMPTY};

    fn save(name: &str, pixels: &[u8], width: usize, height: usize) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("pictures");
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join(name)).unwrap();
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(pixels).unwrap();
    }

    /// Lays `top` (`w` x `h`) over `under` (`stride` wide) at (`x0`, `y0`), as the game's UI does.
    fn lay(under: &mut [u8], stride: usize, top: &[u8], w: usize, h: usize, x0: usize, y0: usize) {
        for y in 0..h {
            for x in 0..w {
                let s = &top[(y * w + x) * 4..][..4];
                let d = &mut under[((y0 + y) * stride + x0 + x) * 4..][..4];
                let a = s[3] as u32;
                for i in 0..3 {
                    d[i] = ((s[i] as u32 * a + d[i] as u32 * (255 - a)) / 255) as u8;
                }
                d[3] = 255;
            }
        }
    }

    /// The whole screen area of a game: the board, its pieces and marks, and both clocks.
    fn compose(p: &Position, white_at_bottom: bool, marks: &[(Mark, u8)], clocks: [&str; 2], white_runs: bool) -> (Vec<u8>, usize, usize) {
        let (w, h) = (BOARD, BOARD + 2 * (PANEL_H + 10));
        let top = PANEL_H + 10;
        let mut screen = vec![90u8; w * h * 4];
        let mut b = vec![0u8; BOARD * BOARD * 4];
        board(&mut b);
        lay(&mut screen, w, &b, BOARD, BOARD, 0, top);
        let mut sprite = vec![0u8; SQUARE * SQUARE * 4];
        for sq in 0..64u8 {
            if p.board[sq as usize] != EMPTY {
                piece(p.board[sq as usize], &mut sprite);
                let (x, y) = square_origin(sq, white_at_bottom);
                lay(&mut screen, w, &sprite, SQUARE, SQUARE, x, top + y);
            }
        }
        for &(m, sq) in marks {
            mark(m, &mut sprite);
            let (x, y) = square_origin(sq, white_at_bottom);
            lay(&mut screen, w, &sprite, SQUARE, SQUARE, x, top + y);
        }
        // The far side's clock above the board, the near side's below.
        let mut plate = vec![0u8; PANEL_W * PANEL_H * 4];
        let mut digit = vec![0u8; GLYPH_W * GLYPH_H * 4];
        for (i, text) in clocks.iter().enumerate() {
            let y = if i == 0 { 0 } else { top + BOARD + 10 };
            let near_is_white = white_at_bottom;
            let runs = if i == 1 { white_runs == near_is_white } else { white_runs != near_is_white };
            panel(runs, &mut plate);
            lay(&mut screen, w, &plate, PANEL_W, PANEL_H, 0, y);
            for (n, ch) in text.bytes().enumerate() {
                glyph(ch, &mut digit);
                lay(&mut screen, w, &digit, GLYPH_W, GLYPH_H, 14 + n * (GLYPH_W + 4), y + 10);
            }
        }
        (screen, w, h)
    }

    fn at(px: &[u8], width: usize, x: usize, y: usize) -> Rgba {
        let i = (y * width + x) * 4;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    #[test]
    fn the_board_has_a_dark_a1_and_a_frame() {
        let mut b = vec![0u8; BOARD * BOARD * 4];
        board(&mut b);
        assert_eq!(square_origin(0, true), (BORDER, BORDER + 7 * SQUARE));
        assert_eq!(at(&b, BOARD, BORDER + 1, BORDER + 7 * SQUARE + 1), DARK);
        assert_eq!(at(&b, BOARD, BORDER + 7 * SQUARE + 1, BORDER + 7 * SQUARE + 1), LIGHT);
        assert_eq!(at(&b, BOARD, 0, 0), FRAME);
        assert!(b.chunks_exact(4).all(|px| px[3] == 255));
        // Turned round, h8 comes to the bottom left: also a dark square, so one picture serves.
        assert_eq!(square_origin(63, false), (BORDER, BORDER + 7 * SQUARE));
        assert_eq!(square_origin(0, false), (BORDER + 7 * SQUARE, BORDER));
    }

    #[test]
    fn pieces_have_their_colour_and_a_clear_ground() {
        let mut s = vec![0u8; SQUARE * SQUARE * 4];
        for k in [PAWN, KNIGHT, BISHOP, ROOK, QUEEN, KING] {
            piece(k, &mut s);
            assert_eq!(at(&s, SQUARE, SQUARE / 2, SQUARE / 2 + 8), WHITE_FILL, "white piece {k}");
            assert_eq!(at(&s, SQUARE, 0, SQUARE - 1), CLEAR);
            piece(k | BLACK, &mut s);
            assert_eq!(at(&s, SQUARE, SQUARE / 2, SQUARE / 2 + 8), BLACK_FILL, "black piece {k}");
        }
    }

    #[test]
    fn marks_leave_the_middle_of_the_square_free_except_the_target_dot() {
        let mut s = vec![0u8; SQUARE * SQUARE * 4];
        for m in Mark::ALL {
            mark(m, &mut s);
            let middle = at(&s, SQUARE, SQUARE / 2, SQUARE / 2);
            assert_eq!(middle[3] != 0, m == Mark::Target, "{m:?}");
            assert!(s.chunks_exact(4).any(|px| px[3] != 0), "{m:?} draws something");
        }
        mark(Mark::Cursor, &mut s);
        assert_eq!(at(&s, SQUARE, 0, 0), CURSOR);
    }

    #[test]
    fn every_clock_character_has_a_glyph() {
        let mut d = vec![0u8; GLYPH_W * GLYPH_H * 4];
        for ch in b"0123456789:" {
            glyph(*ch, &mut d);
            assert!(d.chunks_exact(4).any(|px| px[3] == 255), "{}", *ch as char);
        }
        glyph(b'x', &mut d);
        assert!(d.chunks_exact(4).all(|px| px[3] == 0));
    }

    #[test]
    fn a_game_in_progress_composes() {
        let mut p = Position::start();
        for (from, to) in [(12, 28), (52, 36), (6, 21), (57, 42)] {
            p = p.play(Move { from, to, promotion: 0 });
        }
        // White picked up the knight on f3: its moves are marked, the capture on e5 with corners.
        let mut marks = vec![(Mark::LastMove, 57), (Mark::LastMove, 42), (Mark::Selected, 21)];
        for m in p.legal_moves().as_slice().iter().filter(|m| m.from == 21) {
            marks.push((if p.is_capture(*m) { Mark::Capture } else { Mark::Target }, m.to));
        }
        marks.push((Mark::Cursor, 36));
        assert!(marks.contains(&(Mark::Capture, 36)));
        let (screen, w, h) = compose(&p, true, &marks, ["09:41", "09:55"], true);
        save("game-white.png", &screen, w, h);

        // Scholar's mate seen from black's side: the mated king is marked.
        let mated = Position::from_fen("r1bqkbnr/pppp1Qpp/2n5/4p3/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 0 4").unwrap();
        let marks = [(Mark::LastMove, 29), (Mark::LastMove, 53), (Mark::Check, 60), (Mark::Cursor, 60)];
        let (screen, w, h) = compose(&mated, false, &marks, ["08:02", "00:07"], false);
        save("game-black.png", &screen, w, h);
    }

    #[test]
    fn the_prompt_has_white_letters_edged_in_black_and_a_button() {
        for (name, word) in [("prompt-en.png", b"CHESS".as_slice()), ("prompt-fr.png", b"eCHECS".as_slice())] {
            let mut px = vec![0u8; PROMPT_W * PROMPT_H * 4];
            prompt(word, &mut px);
            // Over a ground like the game's (sand, grass), as it will be seen.
            let mut screen = vec![0u8; PROMPT_W * PROMPT_H * 4];
            for (i, p) in screen.chunks_mut(4).enumerate() {
                let shade = if (i % PROMPT_W) / 40 % 2 == 0 { [150, 120, 95, 255] } else { [70, 90, 50, 255] };
                p.copy_from_slice(&shade);
            }
            lay(&mut screen, PROMPT_W, &px, PROMPT_W, PROMPT_H, 0, 0);
            save(name, &screen, PROMPT_W, PROMPT_H);
            // The last letter is an S: its left side at mid-height is clear, its middle is white.
            let last_x = (PROMPT_BUTTON_X - 27.0 - 21.0 - LETTER_PEN - LETTER_W) as usize;
            let mid = PROMPT_MIDDLE_Y as usize;
            assert_eq!(at(&px, PROMPT_W, last_x + 6, mid), [255, 255, 255, 255], "{name}");
            // The right arm of the D-pad is lit, the left one is not; the corners are clear.
            let button = PROMPT_BUTTON_X as usize;
            assert_eq!(at(&px, PROMPT_W, button + 10, mid), [255, 255, 255, 255]);
            assert_ne!(at(&px, PROMPT_W, button - 10, mid), [255, 255, 255, 255]);
            assert_eq!(at(&px, PROMPT_W, 0, 0)[3], 0);
            assert_eq!(at(&px, PROMPT_W, PROMPT_W - 1, PROMPT_H - 1)[3], 0);
            // Nothing is cut off at the edges.
            for x in 0..PROMPT_W {
                assert_eq!(at(&px, PROMPT_W, x, 0)[3], 0, "{name}: cut at the top, x {x}");
                assert_eq!(at(&px, PROMPT_W, x, PROMPT_H - 1)[3], 0, "{name}: cut at the bottom, x {x}");
            }
            for y in 0..PROMPT_H {
                assert_eq!(at(&px, PROMPT_W, 0, y)[3], 0, "{name}: cut on the left, y {y}");
                assert_eq!(at(&px, PROMPT_W, PROMPT_W - 1, y)[3], 0, "{name}: cut on the right, y {y}");
            }
        }
    }

    #[test]
    fn a_promotion_choice_hides_the_board_under_it() {
        use crate::game::{Promoting, PROMOTIONS};
        // White's a-pawn reaches a8: the four choices go down the a-file, over the pawn itself.
        let p = Position::from_fen("1n2k3/P7/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        let asked = Promoting { from: 48, to: 56, choice: 1 };
        let marks = [(Mark::Selected, 48), (Mark::Target, 56), (Mark::Capture, 57)];
        let (mut screen, w, h) = compose(&p, true, &marks, ["09:41", "03:12"], true);
        let top = PANEL_H + 10;
        let mut sprite = vec![0u8; SQUARE * SQUARE * 4];
        for (n, kind) in PROMOTIONS.iter().enumerate() {
            let (x, y) = square_origin(asked.square(n), true);
            plate(&mut sprite);
            lay(&mut screen, w, &sprite, SQUARE, SQUARE, x, top + y);
            piece(*kind, &mut sprite);
            lay(&mut screen, w, &sprite, SQUARE, SQUARE, x, top + y);
        }
        let (x, y) = square_origin(asked.square(asked.choice), true);
        mark(Mark::Cursor, &mut sprite);
        lay(&mut screen, w, &sprite, SQUARE, SQUARE, x, top + y);
        save("promotion.png", &screen, w, h);
        // The pawn on a7 is under the second plate: none of its square shows through at the edge.
        let (x, y) = square_origin(48, true);
        assert_eq!(at(&screen, w, x + 10, top + y + 10), PLATE);
        // A plate is all there: no see-through pixel.
        plate(&mut sprite);
        assert!(sprite.chunks(4).all(|px| px[3] == 255));
    }
}
