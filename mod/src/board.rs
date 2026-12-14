//! The board on screen: the pictures (`larp_chess_core::render`) handed to the game as textures
//! once, then laid over one another through the game's UI as the game goes.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use larp_chess_core::chess::{kind, BLACK, EMPTY};
use larp_chess_core::game::{Match, PROMOTIONS};
use larp_chess_core::render::{self, Mark};
use zrox::textures::{self, ImageRect, RuntimeTexture, TextureDict};
use zrox::{Game, Result};

/// The gap between the board and a clock, and between a clock's edge and its digits.
const CLOCK_GAP: f32 = 10.0;
/// Kept free above the far clock and below the near one, as a share of the screen's height.
const VERTICAL_MARGIN: f32 = 0.025;
const CLOCK_PAD_X: f32 = 14.0;
const CLOCK_PAD_Y: f32 = 10.0;
const GLYPH_STEP: f32 = render::GLYPH_W as f32 + 4.0;
/// Textures asked of the game on one tick, so their making is spread over a few frames.
const PER_TICK: usize = 4;
/// How often a refused texture is asked for again, and how many times in all.
const RETRY_MS: u64 = 1000;
const MAX_TRIES: u32 = 40;
/// Each pixel of a picture is this many texture pixels a side: the game's UI is 1920 x 1080
/// (found in game: a mod's pictures are placed in the game's real UI pixels, 3840 x 2160 on the
/// Series X path, not on the 1920 x 1080 the movie was made for), so the board is shown well over
/// twice the size it is drawn at.
const DETAIL: usize = 2;
/// The game's UI when its size can't be read: the Series X path's.
const DEFAULT_UI: (f32, f32) = (3840.0, 2160.0);

/// One of the pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tex {
    Board,
    /// A piece, as on the board (kind, with `BLACK` set for black).
    Piece(u8),
    Mark(Mark),
    /// A clock character: 0 to 9, and 10 for the colon.
    Glyph(u8),
    /// A clock's plate: `true` for the side whose clock runs.
    Panel(bool),
    /// The plate under a piece the player can choose (what a pawn becomes).
    Plate,
    /// The mod's line in the game's list of what the buttons do.
    Prompt,
}

const TEX_COUNT: usize = 1 + 12 + 6 + 11 + 2 + 1 + 1;

impl Tex {
    fn index(self) -> usize {
        match self {
            Tex::Board => 0,
            Tex::Piece(p) => 1 + (kind(p) as usize - 1) + if p & BLACK != 0 { 6 } else { 0 },
            Tex::Mark(m) => 13 + Mark::ALL.iter().position(|x| *x == m).unwrap_or(0),
            Tex::Glyph(g) => 19 + g.min(10) as usize,
            Tex::Panel(running) => 30 + running as usize,
            Tex::Plate => 32,
            Tex::Prompt => 33,
        }
    }

    fn from_index(i: usize) -> Tex {
        match i {
            0 => Tex::Board,
            1..=6 => Tex::Piece(i as u8),
            7..=12 => Tex::Piece((i as u8 - 6) | BLACK),
            13..=18 => Tex::Mark(Mark::ALL[i - 13]),
            19..=29 => Tex::Glyph((i - 19) as u8),
            30 | 31 => Tex::Panel(i == 31),
            32 => Tex::Plate,
            _ => Tex::Prompt,
        }
    }

    fn size(self) -> (usize, usize) {
        match self {
            Tex::Board => (render::BOARD, render::BOARD),
            Tex::Piece(_) | Tex::Mark(_) | Tex::Plate => (render::SQUARE, render::SQUARE),
            Tex::Glyph(_) => (render::GLYPH_W, render::GLYPH_H),
            Tex::Panel(_) => (render::PANEL_W, render::PANEL_H),
            // Drawn at its full size, not enlarged: see `pixels`.
            Tex::Prompt => (render::PROMPT_W / DETAIL, render::PROMPT_H / DETAIL),
        }
    }

    /// Its pixels, each drawn [`DETAIL`] times as large: `size()` times `DETAIL` a side.
    fn pixels(self) -> Vec<u8> {
        if self == Tex::Prompt {
            // Smooth letters, drawn at the size they are shown at.
            let mut px = vec![0u8; render::PROMPT_W * render::PROMPT_H * 4];
            render::prompt(if crate::text::french() { b"eCHECS" } else { b"CHESS" }, &mut px);
            return px;
        }
        let (w, h) = self.size();
        let mut px = vec![0u8; w * h * 4];
        match self {
            Tex::Board => render::board(&mut px),
            Tex::Piece(p) => render::piece(p, &mut px),
            Tex::Mark(m) => render::mark(m, &mut px),
            Tex::Glyph(g) => render::glyph(if g < 10 { b'0' + g } else { b':' }, &mut px),
            Tex::Panel(running) => render::panel(running, &mut px),
            Tex::Plate => render::plate(&mut px),
            Tex::Prompt => {}
        }
        let mut fine = vec![0u8; px.len() * DETAIL * DETAIL];
        for y in 0..h * DETAIL {
            for x in 0..w * DETAIL {
                let from = ((y / DETAIL) * w + x / DETAIL) * 4;
                let to = (y * w * DETAIL + x) * 4;
                fine[to..to + 4].copy_from_slice(&px[from..from + 4]);
            }
        }
        fine
    }

    /// The name of its texture dictionary (and of the one texture in it).
    fn name(self) -> String {
        if self == Tex::Prompt {
            // One per language: a texture left by an earlier copy of the mod may be the other's.
            return format!("larpchess_prompt_{}", if crate::text::french() { "fr" } else { "en" });
        }
        format!("larpchess_x{DETAIL}_{:02}", self.index())
    }
}

#[derive(Clone, Copy)]
enum Slot {
    Todo,
    Asked(RuntimeTexture),
    Ready(TextureDict),
}

/// The textures, made once and kept for as long as the mod runs.
pub struct Assets {
    slots: [Slot; TEX_COUNT],
    tries: u32,
    retry_at: u64,
    ready: bool,
    failed: bool,
}

impl Assets {
    pub const fn new() -> Self {
        Self { slots: [Slot::Todo; TEX_COUNT], tries: 0, retry_at: 0, ready: false, failed: false }
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Moves the making of the textures on; call on every tick until [`Assets::ready`].
    pub fn step(&mut self, g: &Game<'_>, now: u64) {
        if self.ready || self.failed {
            return;
        }
        let mut asked = 0;
        let mut all_ready = true;
        for i in 0..TEX_COUNT {
            let tex = Tex::from_index(i);
            match self.slots[i] {
                Slot::Ready(_) => {}
                Slot::Asked(t) => {
                    all_ready = false;
                    if let Some(dict) = t.dict(g) {
                        self.slots[i] = Slot::Ready(dict);
                    } else if t.failed(g) {
                        zrox::log!("larp_chess: the game couldn't make texture {tex:?}: no board on screen");
                        self.failed = true;
                        return;
                    }
                }
                Slot::Todo => {
                    all_ready = false;
                    if asked >= PER_TICK || now < self.retry_at {
                        continue;
                    }
                    asked += 1;
                    let name = tex.name();
                    // Left by an earlier copy of the mod (reloaded without restarting the game).
                    if let Some(dict) = g.texture_dict(&name).filter(|d| d.is_loaded(g)) {
                        dict.hold(g, true);
                        self.slots[i] = Slot::Ready(dict);
                        continue;
                    }
                    let (w, h) = tex.size();
                    match g.create_texture(&name, (w * DETAIL) as u32, (h * DETAIL) as u32, &tex.pixels()) {
                        Ok(t) => self.slots[i] = Slot::Asked(t),
                        Err(e) => {
                            // Too early (the game isn't up yet), most likely: try again later.
                            self.tries += 1;
                            self.retry_at = now + RETRY_MS;
                            if self.tries >= MAX_TRIES {
                                zrox::log!("larp_chess: the game refused texture {tex:?} ({e:?}): no board on screen");
                                self.failed = true;
                                return;
                            }
                        }
                    }
                }
            }
        }
        if all_ready {
            self.ready = true;
            zrox::log!("larp_chess: board textures ready ({TEX_COUNT})");
        }
    }

    fn dict(&self, tex: Tex) -> Option<TextureDict> {
        match self.slots[tex.index()] {
            Slot::Ready(d) => Some(d),
            _ => None,
        }
    }
}

/// Where the board goes, in the game's UI pixels, and how large.
#[derive(Clone, Copy)]
pub struct Layout {
    /// The board's top-left corner.
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

/// Which side of the screen the board is on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Centre,
    Right,
}

impl Layout {
    /// The board on `side`, `width_percent` of the screen wide (less if the clocks above and
    /// below wouldn't fit the height), `margin` thousandths of the screen's width from its edge,
    /// centred top to bottom with its clocks. Call on the mod's own tick (it reads the game's UI
    /// size).
    pub fn placed(side: Side, width_percent: f32, margin: f32) -> Layout {
        // SAFETY: on Z-ROX's home thread, inside the hook (a tick of the mod).
        let (ui_w, ui_h) = unsafe { zrox_rt::ui::extent() }.unwrap_or(DEFAULT_UI);
        let margin = ui_w * margin / 1000.0;
        let vertical_margin = ui_h * VERTICAL_MARGIN;
        let clock = render::PANEL_H as f32 + CLOCK_GAP;
        let tall = render::BOARD as f32 + 2.0 * clock;
        let scale = (ui_w * width_percent / 100.0 / render::BOARD as f32).min((ui_h - 2.0 * vertical_margin) / tall);
        zrox::log!("larp_chess: UI {ui_w} x {ui_h}, board {width_percent} % wide (scale {scale:.2})");
        let wide = render::BOARD as f32 * scale;
        let x = match side {
            Side::Left => margin,
            Side::Centre => (ui_w - wide) / 2.0,
            Side::Right => ui_w - margin - wide,
        };
        Layout { x, y: (ui_h - tall * scale) / 2.0 + clock * scale, scale }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Item {
    id: u32,
    tex: Tex,
    x: f32,
    y: f32,
}

/// What is on screen now.
pub struct Screen {
    layout: Layout,
    shown: Vec<Item>,
    /// Goes up whenever something under the marks and digits changes (see [`Screen::show`]).
    stamp: u32,
}

const ID_BOARD: u32 = 1;
const ID_PIECE: u32 = 100;
const ID_TARGET: u32 = 200;
const ID_LAST_FROM: u32 = 300;
const ID_LAST_TO: u32 = 301;
const ID_CHECK: u32 = 302;
const ID_SELECTED: u32 = 303;
const ID_CURSOR: u32 = 304;
const ID_PANEL: u32 = 400;
const ID_GLYPH: u32 = 410;
const ID_CHOICE_PLATE: u32 = 500;
const ID_CHOICE_PIECE: u32 = 510;
const ID_CHOICE_CURSOR: u32 = 520;

impl Screen {
    pub fn new(layout: Layout) -> Self {
        Self { layout, shown: Vec::new(), stamp: 0 }
    }

    /// Puts the game on screen as it stands, changing only what differs from what is there.
    pub fn show(&mut self, g: &Game<'_>, assets: &Assets, m: &Match) -> Result<()> {
        let white_at_bottom = m.player_white();
        let at = |sq: u8| {
            let (x, y) = render::square_origin(sq, white_at_bottom);
            (x as f32, y as f32)
        };
        let top = -(render::PANEL_H as f32) - CLOCK_GAP;
        let bottom = render::BOARD as f32 + CLOCK_GAP;
        let running = m.ending().is_none();

        // What lies underneath: the board, the pieces and the clocks' plates.
        let mut items = vec![Item { id: ID_BOARD, tex: Tex::Board, x: 0.0, y: 0.0 }];
        for sq in 0..64u8 {
            let piece = m.position().board[sq as usize];
            if piece != EMPTY {
                let (x, y) = at(sq);
                items.push(Item { id: ID_PIECE + sq as u32, tex: Tex::Piece(piece), x, y });
            }
        }
        items.push(Item { id: ID_PANEL, tex: Tex::Panel(running && !m.players_turn()), x: 0.0, y: top });
        items.push(Item { id: ID_PANEL + 1, tex: Tex::Panel(running && m.players_turn()), x: 0.0, y: bottom });

        // The game's UI puts a picture that is new over all those already there. So when anything
        // underneath changed, the marks and digits are shown anew too (told apart by a shift too
        // small to see), which puts them back on top.
        let under_changed = items.iter().any(|i| !self.shown.contains(i))
            || self.shown.iter().any(|s| is_under(s.id) && !items.iter().any(|i| i.id == s.id));
        if under_changed {
            self.stamp = self.stamp.wrapping_add(1);
        }
        let shift = (self.stamp % 2) as f32 * 0.02;

        let mark = |id: u32, m: Mark, sq: u8, items: &mut Vec<Item>| {
            let (x, y) = at(sq);
            items.push(Item { id, tex: Tex::Mark(m), x: x + shift, y });
        };
        if let Some(last) = m.last_move() {
            mark(ID_LAST_FROM, Mark::LastMove, last.from, &mut items);
            mark(ID_LAST_TO, Mark::LastMove, last.to, &mut items);
        }
        if let Some(king) = m.checked_king() {
            mark(ID_CHECK, Mark::Check, king, &mut items);
        }
        if let Some(sq) = m.selected() {
            mark(ID_SELECTED, Mark::Selected, sq, &mut items);
            for t in m.targets() {
                let kind = if m.position().is_capture(t) { Mark::Capture } else { Mark::Target };
                mark(ID_TARGET + t.to as u32, kind, t.to, &mut items);
            }
        }
        let promoting = m.promoting();
        if running && promoting.is_none() {
            mark(ID_CURSOR, Mark::Cursor, m.cursor(), &mut items);
        }
        if let Some(asked) = promoting {
            // What the pawn can become, down its file from the square it reaches, each on a plate
            // that hides the board under it; the cursor is on the one chosen for now. They come
            // last, so they lie over the pieces and marks of those squares.
            let colour = if m.player_white() { 0 } else { BLACK };
            for (n, piece) in PROMOTIONS.iter().enumerate() {
                let (x, y) = at(asked.square(n));
                items.push(Item { id: ID_CHOICE_PLATE + n as u32, tex: Tex::Plate, x: x + shift, y });
                items.push(Item { id: ID_CHOICE_PIECE + n as u32, tex: Tex::Piece(piece | colour), x: x + shift, y });
            }
            mark(ID_CHOICE_CURSOR, Mark::Cursor, asked.square(asked.choice), &mut items);
        }
        for (row, player) in [(0u32, false), (1, true)] {
            let y = if player { bottom } else { top } + CLOCK_PAD_Y;
            for (n, ch) in m.clock_text(player).iter().enumerate() {
                let glyph = if *ch == b':' { 10 } else { ch - b'0' };
                let x = CLOCK_PAD_X + n as f32 * GLYPH_STEP + shift;
                items.push(Item { id: ID_GLYPH + row * 10 + n as u32, tex: Tex::Glyph(glyph), x, y });
            }
        }

        for old in &self.shown {
            if !items.iter().any(|i| i.id == old.id) {
                g.hide_image(old.id);
            }
        }
        let Layout { x: x0, y: y0, scale } = self.layout;
        for item in &items {
            if self.shown.contains(item) {
                continue;
            }
            let Some(dict) = assets.dict(item.tex) else { continue };
            let (w, h) = item.tex.size();
            let rect = ImageRect { x: x0 + item.x * scale, y: y0 + item.y * scale, width: w as f32 * scale, height: h as f32 * scale };
            g.show_image(item.id, dict, textures::hash(&item.tex.name()), rect)?;
        }
        self.shown = items;
        Ok(())
    }

    /// Takes everything off the screen.
    pub fn hide(&mut self, g: &Game<'_>) {
        for item in self.shown.drain(..) {
            g.hide_image(item.id);
        }
    }
}

const ID_PROMPT: u32 = 900;
/// The game's interface is laid out for a screen this wide; its list of what the buttons do is
/// at the bottom right. Measured on a picture of the game: the buttons' middles are this far
/// from the left, the lines this far apart, and the first of the game's own lines this far down
/// (as shares of the screen's width and height).
const UI_WIDE: f32 = 3840.0;
const LIST_BUTTON_X: f32 = 0.972;
const LIST_FIRST_Y: f32 = 0.849;
const LIST_STEP_Y: f32 = 0.048;

/// The mod's line in the game's list of what the buttons do while a pedestrian is aimed at:
/// "CHESS" and the D-pad's right arm, one line above the game's own.
#[derive(Default)]
pub struct Prompt {
    shown: bool,
}

impl Prompt {
    pub const fn new() -> Self {
        Self { shown: false }
    }

    /// Shows the line or takes it away. Call on the mod's own tick.
    pub fn set(&mut self, g: &Game<'_>, assets: &Assets, on: bool) {
        if on == self.shown {
            return;
        }
        if !on {
            g.hide_image(ID_PROMPT);
            self.shown = false;
            return;
        }
        let Some(dict) = assets.dict(Tex::Prompt) else { return };
        // SAFETY: on Z-ROX's home thread, inside the hook (a tick of the mod).
        let (ui_w, ui_h) = unsafe { zrox_rt::ui::extent() }.unwrap_or(DEFAULT_UI);
        let scale = ui_w / UI_WIDE;
        let rect = ImageRect {
            x: ui_w * LIST_BUTTON_X - render::PROMPT_BUTTON_X * scale,
            y: ui_h * (LIST_FIRST_Y - LIST_STEP_Y) - render::PROMPT_MIDDLE_Y * scale,
            width: render::PROMPT_W as f32 * scale,
            height: render::PROMPT_H as f32 * scale,
        };
        if g.show_image(ID_PROMPT, dict, textures::hash(&Tex::Prompt.name()), rect).is_ok() {
            self.shown = true;
        }
    }
}

fn is_under(id: u32) -> bool {
    id == ID_BOARD || (ID_PIECE..ID_PIECE + 64).contains(&id) || id == ID_PANEL || id == ID_PANEL + 1
}
