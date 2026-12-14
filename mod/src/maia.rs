//! Maia, the opponent that plays like people do: where it was installed beside the mod, and how
//! it is started from inside the game. The talking itself is `larp_chess_core::engine`.
//!
//! It is found in `LarpChess\maia` next to the loader (`mods\LarpChess.dll`): `lc0.exe` with its
//! libraries, and one network per strength (`maia-1100.pb.gz` … `maia-1900.pb.gz`, named after
//! the rating of the players each learnt from).
//!
//! There is no network under 1100. A weaker pedestrian is the 1100 network played with less care
//! (`larp_chess_core::uci::Care`): how much less was measured, a thousand games a setting against
//! that network played with all its care (the measurement is among the core's tests). The ratings
//! under 1100 are therefore as good as that measure: steps of about a hundred points, counted
//! down from a 1100 that is itself only what the network's makers say.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;

use larp_chess_core::engine::Engine;
use larp_chess_core::uci::Care;
use zrox_rt::win32 as host;

/// The weakest and the strongest opponent, the step from one to the next, and the weakest
/// network: under it, that network is played with less care.
pub const WEAKEST: u32 = 600;
pub const STRONGEST: u32 = 1900;
pub const STEP: u32 = 100;
const LOWEST_NETWORK: u32 = 1100;

/// The care an opponent of `rating` takes: all of it from the weakest network up; under it, so
/// many lapses and slips in a thousand moves, as measured (about 100, 200, 300, 400 and 500
/// points under the network).
fn care(rating: u32) -> Care {
    match rating {
        1100.. => Care::FULL,
        1000..=1099 => Care::less(300, 0),
        900..=999 => Care::less(550, 0),
        800..=899 => Care::less(850, 0),
        700..=799 => Care::less(900, 100),
        _ => Care::less(800, 200),
    }
}

const LOADER: &str = "LarpChess.dll";
const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;

/// A system function by name. The newer ones live in kernelbase and are only forwarded from
/// kernel32, by a route the runtime can't follow, so kernelbase is asked first.
fn resolve(name: &str) -> Option<*const c_void> {
    // SAFETY: both modules are in every Windows process.
    unsafe { host::resolve_proc("kernelbase.dll", name).or_else(|| host::resolve_proc("kernel32.dll", name)) }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(core::iter::once(0)).collect()
}

/// The folder Maia was installed in, without a trailing separator.
fn folder() -> Result<String, String> {
    // SAFETY: the name is looked up among the loaded modules only.
    let loader = unsafe { host::find_module(LOADER) }.ok_or_else(|| format!("{LOADER} is not loaded"))?;
    let name_of = resolve("GetModuleFileNameW").ok_or("GetModuleFileNameW not found")?;
    // SAFETY: the pointer is the system's function of that name, with this signature.
    let name_of: unsafe extern "system" fn(*const u8, *mut u16, u32) -> u32 = unsafe { core::mem::transmute(name_of) };
    let mut path = [0u16; 600];
    // SAFETY: `path` is writable for the length given.
    let n = unsafe { name_of(loader, path.as_mut_ptr(), path.len() as u32) } as usize;
    if n == 0 || n >= path.len() {
        return Err(format!("the path of {LOADER} can't be read"));
    }
    let path = String::from_utf16_lossy(&path[..n]);
    let mods = &path[..path.rfind('\\').ok_or("the loader's path has no folder")?];
    Ok(format!("{mods}\\LarpChess\\maia"))
}

fn exists(path: &str) -> bool {
    let Some(attributes_of) = resolve("GetFileAttributesW") else { return false };
    // SAFETY: the pointer is the system's function of that name, with this signature; the path
    // ends with a zero.
    unsafe {
        let attributes_of: unsafe extern "system" fn(*const u16) -> u32 = core::mem::transmute(attributes_of);
        attributes_of(wide(path).as_ptr()) != INVALID_FILE_ATTRIBUTES
    }
}

/// Starts Maia at the strength `rating` (a multiple of [`STEP`] from [`WEAKEST`] to
/// [`STRONGEST`]).
pub fn start(rating: u32, now: u64) -> Result<Engine, String> {
    let folder = folder()?;
    let program = format!("{folder}\\lc0.exe");
    let weights = format!("{folder}\\maia-{}.pb.gz", rating.clamp(LOWEST_NETWORK, STRONGEST));
    for file in [&program, &weights] {
        if !exists(file) {
            return Err(format!("{file} is not there"));
        }
    }
    let mut engine = Engine::start(resolve, &program, &weights, &folder, now)?;
    engine.set_care(care(rating));
    Ok(engine)
}
