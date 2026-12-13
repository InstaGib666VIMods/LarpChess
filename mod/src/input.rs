//! What the player holds and has just pressed, from whichever source works: the game's own
//! controller readings (`gamepad.rs`) or, failing that, XInput (`pad.rs`).

use crate::gamepad;
use crate::pad::Pad;

/// The game not reading its controller for this long means its readings can't be relied on.
const SILENT_MS: u64 = 1000;

/// The controller on one tick ([`gamepad::bits`]).
#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub held: u32,
    /// Held now and not on the tick before.
    pub pressed: u32,
    /// The game's own readings were the source (so they can be blocked).
    pub hooked: bool,
}

impl Frame {
    pub fn held(&self, bit: u32) -> bool {
        self.held & bit != 0
    }

    pub fn pressed(&self, bit: u32) -> bool {
        self.pressed & bit != 0
    }
}

pub struct Input {
    pad: Pad,
    held: u32,
    /// When the game last took a reading.
    read_at: u64,
}

impl Input {
    pub const fn new() -> Self {
        Self { pad: Pad::new(), held: 0, read_at: 0 }
    }

    pub fn poll(&mut self, now: u64) -> Frame {
        let hooked = match gamepad::take() {
            Some((seen, reads)) if reads > 0 => {
                self.read_at = now;
                Some(seen)
            }
            // No reading since the last tick (two ticks in one frame): nothing changed. But a
            // game that stopped reading altogether is not a source any more.
            Some(_) if now.saturating_sub(self.read_at) < SILENT_MS => Some(self.held),
            _ => None,
        };
        let held = hooked.unwrap_or_else(|| self.pad.read(now).unwrap_or(0));
        let pressed = held & !self.held;
        self.held = held;
        Frame { held, pressed, hooked: hooked.is_some() }
    }
}
