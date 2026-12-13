//! The gamepad read straight from Windows (XInput): the fallback for when the game's own
//! readings can't be watched (`gamepad.rs`).
//!
//! Larp itself reads the pad through XInput, so the library is already in the process; nothing is
//! loaded here. With no XInput pad (a DualSense read another way, keyboard and mouse) every read
//! is `None`.

use core::ffi::c_void;

use zrox::host;

use crate::gamepad::bits;

/// How far LT must be pulled (0..=255) to count as held, and the stick pushed to count as a
/// direction.
const TRIGGER_HELD: u8 = 60;
const STICK_FAR: i16 = 20000;
/// With no pad found, look again this often: asking for an empty slot is slow.
const RESCAN_MS: u64 = 3000;

#[repr(C)]
#[derive(Default)]
struct XinputGamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[repr(C)]
#[derive(Default)]
struct XinputState {
    packet: u32,
    gamepad: XinputGamepad,
}

type GetState = unsafe extern "system" fn(u32, *mut XinputState) -> u32;

pub struct Pad {
    get_state: Option<GetState>,
    /// Whether the library was looked for (once).
    resolved: bool,
    slot: Option<u32>,
    rescan_at: u64,
}

impl Pad {
    pub const fn new() -> Self {
        Self { get_state: None, resolved: false, slot: None, rescan_at: 0 }
    }

    /// What the pad holds right now ([`bits`]); `None` without a pad.
    pub fn read(&mut self, now: u64) -> Option<u32> {
        if !self.resolved {
            self.resolved = true;
            self.get_state = resolve();
        }
        let get_state = self.get_state?;
        if let Some(slot) = self.slot {
            if let Some(r) = read_slot(get_state, slot) {
                return Some(r);
            }
            // Unplugged: look for it again later.
            self.slot = None;
            self.rescan_at = now + RESCAN_MS;
            return None;
        }
        if now < self.rescan_at {
            return None;
        }
        self.rescan_at = now + RESCAN_MS;
        for slot in 0..4 {
            if let Some(r) = read_slot(get_state, slot) {
                self.slot = Some(slot);
                return Some(r);
            }
        }
        None
    }
}

fn resolve() -> Option<GetState> {
    for module in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll", "xinputuap.dll"] {
        // SAFETY: a Windows x64 process; only modules already loaded are looked at.
        if let Some(p) = unsafe { host::resolve_proc(module, "XInputGetState") } {
            // SAFETY: XInputGetState's documented signature.
            return Some(unsafe { core::mem::transmute::<*const c_void, GetState>(p) });
        }
    }
    None
}

fn read_slot(get_state: GetState, slot: u32) -> Option<u32> {
    let mut state = XinputState::default();
    // SAFETY: a valid slot (0..4) and a state the call fills in.
    if unsafe { get_state(slot, &mut state) } != 0 {
        return None;
    }
    let pad = &state.gamepad;
    let mut held = 0;
    for (button, bit) in [
        (0x0001, bits::UP),
        (0x0002, bits::DOWN),
        (0x0004, bits::LEFT),
        (0x0008, bits::RIGHT),
        (0x1000, bits::A),
        (0x2000, bits::B),
        (0x4000, bits::X),
        (0x8000, bits::Y),
    ] {
        if pad.buttons & button != 0 {
            held |= bit;
        }
    }
    if pad.thumb_ly > STICK_FAR {
        held |= bits::STICK_UP;
    } else if pad.thumb_ly < -STICK_FAR {
        held |= bits::STICK_DOWN;
    }
    if pad.thumb_lx > STICK_FAR {
        held |= bits::STICK_RIGHT;
    } else if pad.thumb_lx < -STICK_FAR {
        held |= bits::STICK_LEFT;
    }
    if pad.left_trigger >= TRIGGER_HELD {
        held |= bits::LT;
    }
    Some(held)
}
