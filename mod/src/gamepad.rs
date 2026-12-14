//! The controller as the game itself reads it, and a way to keep it from the character while a
//! game of chess is on.
//!
//! The game reads its controller through GameInput, which Larp provides: every reading's
//! `GetGamepadState` goes through one table of Larp's. That entry is swapped for ours, which asks
//! Larp's own, notes what is held (so the mod sees every press, even a short one between two of
//! its own ticks, and the keyboard too, which Larp hands the game as a controller), and, while
//! the block is on, hands the game a controller at rest: only Menu (pause) and the right stick
//! (the camera) get through. Adapted from LarpFPV's `pad_block.rs` (GPL-3.0-or-later).
//!
//! Found at run time from the game's own import of `GameInputCreate`, so it follows Larp updates;
//! the import's place is that of game build 1.0.2.1. Where it can't be installed the mod reads
//! the pad through XInput instead (`pad.rs`) and the character keeps the controller.

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// What the mod cares about on a controller, whichever way it was read.
pub mod bits {
    pub const UP: u32 = 1 << 0;
    pub const DOWN: u32 = 1 << 1;
    pub const LEFT: u32 = 1 << 2;
    pub const RIGHT: u32 = 1 << 3;
    pub const A: u32 = 1 << 4;
    pub const B: u32 = 1 << 5;
    pub const X: u32 = 1 << 6;
    pub const Y: u32 = 1 << 7;
    /// The left stick pushed far one way.
    pub const STICK_UP: u32 = 1 << 8;
    pub const STICK_DOWN: u32 = 1 << 9;
    pub const STICK_LEFT: u32 = 1 << 10;
    pub const STICK_RIGHT: u32 = 1 << 11;
    /// The left trigger pulled.
    pub const LT: u32 = 1 << 12;
}

/// GameInput's `IGameInputReading::GetGamepadState`: slot 22 of the reading's table.
const GAMEPAD_STATE_SLOT: usize = 22;
/// `GameInputGamepadButtons`.
const GI_MENU: u32 = 0x1;
const GI_A: u32 = 0x4;
const GI_B: u32 = 0x8;
const GI_X: u32 = 0x10;
const GI_Y: u32 = 0x20;
const GI_UP: u32 = 0x40;
const GI_DOWN: u32 = 0x80;
const GI_LEFT: u32 = 0x100;
const GI_RIGHT: u32 = 0x200;
/// The programs that run the game and hold its GameInput. Larp is looked for first.
const TRANSLATORS: [&str; 2] = ["larp.exe", "vodka.exe"];
/// How far the stick must be pushed (0..1) to count as a direction, and LT to count as pulled.
const STICK_FAR: f32 = 0.6;
const TRIGGER_HELD: f32 = 0.25;

static BLOCKING: AtomicBool = AtomicBool::new(false);
/// Buttons the game is shown as held whatever the player does, and until when (ms,
/// `sys::now_ms`): see [`press`].
static PRESSED: AtomicU32 = AtomicU32::new(0);
static PRESSED_UNTIL: AtomicU64 = AtomicU64::new(0);
/// What the game takes the phone out on, and puts it away on.
pub const PHONE_OUT: u32 = GI_UP;
pub const PHONE_AWAY: u32 = GI_B;
/// When the mod last asked for the block (ms, `sys::now_ms`): a mod that stopped running (the
/// game paused its scripts, a loading screen) must not leave the controller blocked.
static RENEWED: AtomicU64 = AtomicU64::new(0);
/// How long a block lasts without being asked for again. Well over the longest gap between two
/// of the mod's ticks (half a second now and then): a shorter hold let the character jump, turn
/// or take its phone out in the middle of a game.
const BLOCK_HOLD_MS: u64 = 3000;
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// 0 not tried yet, 1 installed, 2 gave up.
static STATE: AtomicUsize = AtomicUsize::new(0);
static TRIES: AtomicUsize = AtomicUsize::new(0);
/// Everything held in any reading since the mod last looked ([`bits`]).
static SEEN: AtomicU32 = AtomicU32::new(0);
/// How many readings the game took (wraps).
static READS: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct PadState {
    buttons: u32,
    left_trigger: f32,
    right_trigger: f32,
    left_x: f32,
    left_y: f32,
    right_x: f32,
    right_y: f32,
}

type GetGamepadState = unsafe extern "system" fn(*const c_void, *mut PadState) -> bool;

fn held(state: &PadState) -> u32 {
    let mut held = 0;
    for (button, bit) in [
        (GI_UP, bits::UP),
        (GI_DOWN, bits::DOWN),
        (GI_LEFT, bits::LEFT),
        (GI_RIGHT, bits::RIGHT),
        (GI_A, bits::A),
        (GI_B, bits::B),
        (GI_X, bits::X),
        (GI_Y, bits::Y),
    ] {
        if state.buttons & button != 0 {
            held |= bit;
        }
    }
    if state.left_y > STICK_FAR {
        held |= bits::STICK_UP;
    } else if state.left_y < -STICK_FAR {
        held |= bits::STICK_DOWN;
    }
    if state.left_x > STICK_FAR {
        held |= bits::STICK_RIGHT;
    } else if state.left_x < -STICK_FAR {
        held |= bits::STICK_LEFT;
    }
    if state.left_trigger > TRIGGER_HELD {
        held |= bits::LT;
    }
    held
}

unsafe extern "system" fn gamepad_state(this: *const c_void, out: *mut PadState) -> bool {
    let original: GetGamepadState = core::mem::transmute(ORIGINAL.load(Ordering::Acquire));
    let ok = original(this, out);
    if ok && !out.is_null() {
        SEEN.fetch_or(held(&*out), Ordering::Relaxed);
        READS.fetch_add(1, Ordering::Relaxed);
        let fresh = zrox_rt::sys::now_ms().saturating_sub(RENEWED.load(Ordering::Relaxed)) < BLOCK_HOLD_MS;
        if BLOCKING.load(Ordering::Relaxed) && fresh {
            let (menu, right_x, right_y) = ((*out).buttons & GI_MENU, (*out).right_x, (*out).right_y);
            out.write(PadState { buttons: menu, left_trigger: 0.0, right_trigger: 0.0, left_x: 0.0, left_y: 0.0, right_x, right_y });
        }
        if zrox_rt::sys::now_ms() < PRESSED_UNTIL.load(Ordering::Relaxed) {
            (*out).buttons |= PRESSED.load(Ordering::Relaxed);
        }
    }
    ok
}

/// Keeps the controller from the character for the next moments (call on every tick of a game),
/// or gives it back at once.
pub fn block(on: bool) {
    BLOCKING.store(on, Ordering::Relaxed);
    if on {
        RENEWED.store(zrox_rt::sys::now_ms(), Ordering::Relaxed);
    }
}

/// Shows the game `buttons` ([`PHONE_OUT`], [`PHONE_AWAY`]) as held for the next `ms`, blocked
/// controller or not: the mod pressing a button for the player.
pub fn press(buttons: u32, ms: u64) {
    PRESSED.store(buttons, Ordering::Relaxed);
    PRESSED_UNTIL.store(zrox_rt::sys::now_ms() + ms, Ordering::Relaxed);
}

/// Whether the game's readings go through here.
pub fn installed() -> bool {
    STATE.load(Ordering::Relaxed) == 1
}

/// What was held in the readings the game took since the last call ([`bits`]), and how many
/// readings that was. `None` until the hook is in.
pub fn take() -> Option<(u32, u32)> {
    if !installed() {
        return None;
    }
    static LAST_READS: AtomicU32 = AtomicU32::new(0);
    let reads = READS.load(Ordering::Relaxed);
    let since = reads.wrapping_sub(LAST_READS.swap(reads, Ordering::Relaxed));
    Some((SEEN.swap(0, Ordering::Relaxed), since))
}

/// Swaps the table entry in, once; called each tick until it worked (the game may not have a
/// reading yet in its first moments). Gives up quietly after a while.
pub fn install() {
    if STATE.load(Ordering::Relaxed) != 0 {
        return;
    }
    let tries = TRIES.fetch_add(1, Ordering::Relaxed);
    if tries > 6000 {
        STATE.store(2, Ordering::Relaxed);
        zrox::log!("larp_chess: controller: no GameInput reading found; reading the pad through XInput instead, and the character keeps the controller during a game");
        return;
    }
    // SAFETY: reads the game's mapped image and calls Larp's GameInput as the game does.
    match unsafe { try_install() } {
        Ok(()) => {
            STATE.store(1, Ordering::Relaxed);
            // SAFETY: only looks the module up.
            let name = unsafe { translator() }.map_or("?", |(name, _)| name);
            zrox::log!("larp_chess: controller ready (GameInput GetGamepadState in {name})");
        }
        Err(Some(e)) => {
            STATE.store(2, Ordering::Relaxed);
            zrox::log!("larp_chess: controller: {e}; reading the pad through XInput instead, and the character keeps the controller during a game");
        }
        Err(None) => {} // no reading yet: next tick
    }
}

unsafe fn try_install() -> Result<(), Option<&'static str>> {
    // Not bound yet in the first moments: next tick.
    let create = game_import().ok_or(None)?;
    let create: unsafe extern "system" fn(*mut *const *const usize) -> i32 = core::mem::transmute(create);
    let mut input: *const *const usize = core::ptr::null();
    if create(&mut input) < 0 || input.is_null() {
        return Err(Some("GameInputCreate failed"));
    }
    let table = *input;
    if !in_translator(*table.add(4)) {
        return Err(Some("GameInput's table is not code"));
    }
    // IGameInput::GetCurrentReading(kind, device, reading): slot 4; any kind.
    let current: unsafe extern "system" fn(*const c_void, u32, *const c_void, *mut *const *const usize) -> i32 =
        core::mem::transmute(*table.add(4));
    let mut reading: *const *const usize = core::ptr::null();
    if current(input.cast(), u32::MAX, core::ptr::null(), &mut reading) < 0 || reading.is_null() {
        return Err(None);
    }
    let rtable = *reading as *mut usize;
    let release: unsafe extern "system" fn(*const c_void) -> u32 = core::mem::transmute(*rtable.add(2));
    let slot = rtable.add(GAMEPAD_STATE_SLOT);
    let result = patch(slot);
    release(reading.cast());
    result
}

unsafe fn patch(slot: *mut usize) -> Result<(), Option<&'static str>> {
    let api = zrox_rt::win32::api().ok_or(Some("no Win32 API"))?;
    let ours = gamepad_state as *const () as usize;
    let current = slot.read_volatile();
    if current == ours {
        return Ok(());
    }
    if current == 0 {
        return Err(Some("empty GetGamepadState entry"));
    }
    if !in_translator(current) {
        // Another mod's entry (LarpFPV's block, say): ours goes in front and calls it.
        zrox::log!("larp_chess: controller: GetGamepadState already points outside Larp; chaining to it");
    }
    ORIGINAL.store(current, Ordering::Release);
    let mut old = 0u32;
    if (api.virtual_protect)(slot as *const c_void, 8, 0x04 /* PAGE_READWRITE */, &mut old) == 0 {
        return Err(Some("VirtualProtect failed"));
    }
    slot.write_volatile(ours);
    let mut unused = 0u32;
    (api.virtual_protect)(slot as *const c_void, 8, old, &mut unused);
    Ok(())
}

/// The game's import slot for GameInput.dll's ordinal 1 (GameInputCreate), game build 1.0.2.1 (the
/// only build the loader links this mod into). Larp clears the import table after binding, so the
/// slot is taken from the file's table, not looked up at run time.
const GAMEINPUT_CREATE_IAT_RVA: u32 = 0x0679_3F10;

/// Where Larp bound the game's GameInputCreate, once it has.
unsafe fn game_import() -> Option<usize> {
    if zrox::hooks::game_base() == 0 {
        return None;
    }
    let bound = (zrox_rt::link::game_addr(GAMEINPUT_CREATE_IAT_RVA) as *const usize).read_volatile();
    // Only once bound to Larp's code (before binding it still holds the import's thunk).
    in_translator(bound).then_some(bound)
}

/// The program running the game: its name and where its image is.
unsafe fn translator() -> Option<(&'static str, *const u8)> {
    TRANSLATORS.iter().find_map(|&name| zrox_rt::win32::find_module(name).map(|base| (name, base)))
}

/// Whether `addr` lies in the translator's image (larp.exe or vodka.exe), where its GameInput code
/// and tables are.
unsafe fn in_translator(addr: usize) -> bool {
    let Some((_, base)) = translator() else { return false };
    let base = base as usize;
    let nt = base + (base as *const u8).add(0x3C).cast::<u32>().read_unaligned() as usize;
    let size = ((nt + 24 + 56) as *const u32).read_unaligned() as usize; // SizeOfImage
    addr >= base && addr < base + size
}
