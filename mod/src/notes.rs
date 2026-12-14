//! The mod's messages in the game's hint box, one at a time and each for its own time.
//!
//! The game queues the texts it is given and shows them one after the other, and a text asked for
//! a given time has been seen to stay up long past it. So the timing is kept here: a text is put
//! up with no end, and taken down by [`tick`] when its time is over; what was said meanwhile
//! either takes its place at once ([`say`]), waits its turn ([`then`]), or is left unsaid when
//! something that matters more is up ([`brief`]).
//!
//! What a pedestrian says comes before the text it goes with ([`spoken`]), or goes to the game's
//! subtitles where the player asked for that.

use alloc::collections::VecDeque;
use alloc::string::String;
use core::cell::RefCell;

use zrox::Game;

/// "Until taken down", for the game.
const NO_END_MS: u32 = 3_600_000;
/// How long a text stays up for it to be read: so much a letter, within bounds.
const MS_PER_LETTER: u64 = 65;
const SHORTEST_MS: u64 = 3000;
const LONGEST_MS: u64 = 10_000;

struct Notes {
    /// The texts waiting for the one that is up, each with how long it is to stay.
    waiting: VecDeque<(String, u64)>,
    /// When the text that is up comes down (`g.now_ms()`); 0: nothing is up.
    until: u64,
    /// The text that is up stays until [`release`] (the hint over a pedestrian).
    held: bool,
    /// The text that is up is a passing remark ([`brief`]): another one may take its place.
    passing: bool,
}

struct Shared(RefCell<Notes>);
// SAFETY: only the game's script thread, which runs every one of the mod's ticks, touches it.
unsafe impl Sync for Shared {}

static NOTES: Shared = Shared(RefCell::new(Notes { waiting: VecDeque::new(), until: 0, held: false, passing: false }));

fn put_up(g: &Game<'_>, text: &str) {
    let _ = g.clear_help_text();
    let _ = g.help_text(text, NO_END_MS);
}

/// How long `text` takes to read.
pub fn reading_ms(text: &str) -> u64 {
    (text.chars().count() as u64 * MS_PER_LETTER).clamp(SHORTEST_MS, LONGEST_MS)
}

/// Shows `text` for `ms`, now, in place of whatever is up or waiting.
pub fn say(g: &Game<'_>, text: &str, ms: u64) {
    let mut notes = NOTES.0.borrow_mut();
    notes.waiting.clear();
    notes.held = false;
    notes.passing = false;
    notes.until = g.now_ms() + ms;
    put_up(g, text);
}

/// A passing remark (whose turn it is): shown for `ms` now, unless a text that was to be read is
/// up or waiting, in which case it is left unsaid.
pub fn brief(g: &Game<'_>, text: &str, ms: u64) {
    let mut notes = NOTES.0.borrow_mut();
    if notes.until != 0 && !notes.held && !notes.passing {
        return;
    }
    notes.held = false;
    notes.passing = true;
    notes.until = g.now_ms() + ms;
    put_up(g, text);
}

/// Shows `text` for `ms` once what is up and waiting has had its time (now, if nothing is up).
pub fn then(g: &Game<'_>, text: &str, ms: u64) {
    let mut notes = NOTES.0.borrow_mut();
    if notes.until == 0 || notes.held || notes.passing {
        drop(notes);
        say(g, text, ms);
    } else {
        notes.waiting.push_back((String::from(text), ms));
    }
}

/// Shows `text` until [`release`], unless something else is up (it has its time first).
pub fn hold(g: &Game<'_>, text: &str) {
    let mut notes = NOTES.0.borrow_mut();
    if notes.until == 0 {
        notes.until = u64::MAX;
        notes.held = true;
        notes.passing = false;
        put_up(g, text);
    }
}

/// Takes down the text [`hold`] put up, if it is still the one up.
pub fn release(g: &Game<'_>) {
    let mut notes = NOTES.0.borrow_mut();
    if notes.held {
        notes.held = false;
        notes.until = 0;
        let _ = g.clear_help_text();
    }
}

/// Takes everything down.
pub fn clear(g: &Game<'_>) {
    let mut notes = NOTES.0.borrow_mut();
    notes.waiting.clear();
    notes.held = false;
    if notes.until != 0 {
        notes.until = 0;
        let _ = g.clear_help_text();
    }
}

/// Call on every tick: takes the text down when its time is over and puts the next one up.
pub fn tick(g: &Game<'_>) {
    let mut notes = NOTES.0.borrow_mut();
    let now = g.now_ms();
    if notes.until == 0 || notes.held || now < notes.until {
        return;
    }
    match notes.waiting.pop_front() {
        Some((text, ms)) => {
            notes.until = now + ms;
            notes.passing = false;
            put_up(g, &text);
        }
        None => {
            notes.until = 0;
            let _ = g.clear_help_text();
        }
    }
}

/// `text` with what the pedestrian says: its `line` before it, as the hint box will show the
/// two; or, with `subtitles`, the line in the game's subtitles for `ms` and `text` alone (the
/// game shows subtitles only to players who turned them on, so that is not the default).
pub fn spoken(g: &Game<'_>, subtitles: bool, line: &str, ms: u64, text: &str) -> String {
    if subtitles && g.subtitle(line, ms as u32).is_ok() {
        return String::from(text);
    }
    let mut both = crate::text::quote(line);
    if !text.is_empty() {
        both.push(' ');
        both.push_str(text);
    }
    both
}
