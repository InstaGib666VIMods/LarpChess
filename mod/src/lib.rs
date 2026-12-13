//! LarpChess v0.2: ask a pedestrian for a game of chess, and play it.
//!
//! Aim (LT) at a pedestrian within a few metres and press D-pad right, or press F11 while looking
//! at one: the pedestrian turns to the player and answers yes or no. On a yes a board comes up on
//! screen and the game starts, 10 minutes plus 1 second a move by default, against a small
//! built-in opponent whose care depends on the pedestrian.
//!
//! During a game: D-pad or left stick moves the cursor, A picks a piece up and puts it down, B
//! puts it back, Y twice resigns. The character stands still (the controller is kept from it) and
//! the world goes on; the game is called off if either player is hurt or the pedestrian leaves.
//!
//! Settings (`[mod]` in `larp_chess.toml`):
//! * `accept_percent`: how often a pedestrian who has no reason to refuse says yes. Default 60.
//! * `reach_m`: how far away a pedestrian can be asked. Default 4.5.
//! * `friendly`: `true` makes the asked pedestrian a friend of the player's for the encounter, so
//!   it doesn't take being aimed at for a threat. Default true.
//! * `minutes`, `increment_s`: the clock. Default 10 and 1.
//! * `board_side` (`"right"`, `"left"` or `"center"`), `board_width` (percent of the screen's
//!   width, 20 to 45) and `board_margin` (distance from the screen's edge, in thousandths of its
//!   width): where the board is and how large. Default right, 36, 20.
//! * `debug`: `true` writes what the mod sees to `zrox.log`. Default false.

#![no_std]

extern crate alloc;

mod board;
mod gamepad;
mod input;
mod maia;
mod pad;

use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use core::cell::RefCell;

use gamepad::bits;
use larp_chess_core::engine::Engine;
use larp_chess_core::game::{Button, Ending, Event, Match, Reason};
use zrox::{controls, look_direction, Flow, Gait, Game, Key, Mod, Ped, RelationshipGroup, Result, ScriptHandle, Task, TaskStatus, Vec3};

/// How often the mod looks at things.
const TICK_MS: u64 = 30;
/// The pedestrian takes this long to answer.
const ANSWER_AFTER_MS: u64 = 2500;
/// Nobody can be asked again this soon after an answer or a game.
const COOLDOWN_MS: u64 = 4000;
/// A pedestrian who said no keeps saying no for this long.
const REFUSAL_MEMORY_MS: u64 = 120_000;
/// A pedestrian moving faster than this (m/s) is in a hurry.
const HURRY_SPEED: f32 = 2.5;
/// The pedestrian must be this close to the middle of the view (cosine of the angle).
const AIM_COS: f32 = 0.80;
/// The hint stays up this long after the pedestrian is no longer aimed at.
const HINT_KEEP_MS: u64 = 1000;
/// The game's timer standing still this long means the game is paused.
const PAUSE_AFTER_MS: u64 = 250;
/// A held direction moves the cursor again after this long, then this often.
const REPEAT_FIRST_MS: u64 = 380;
const REPEAT_NEXT_MS: u64 = 130;
/// The opponent is told to stay and face the player again this often, whatever its task says.
const HOLD_EVERY_MS: u64 = 15_000;
/// An opponent this far from where it stood when the game began is on its way out: it is calmed
/// and walked back.
const DRIFT_M: f32 = 1.5;
/// Back this close to its spot, it turns to the player again.
const BACK_M: f32 = 0.8;
/// The opponent is not calmed or sent back more often than this.
const CALM_EVERY_MS: u64 = 2500;
/// An opponent moving this fast (m/s) is running from something: it is let go.
const FLEE_SPEED: f32 = 3.5;
/// A game is called off when the opponent is this far from its spot (it couldn't be brought
/// back), or has been away from it this long.
const LEAVE_M: f32 = 20.0;
const AWAY_MAX_MS: u64 = 25_000;
/// The final position stays on screen this long.
const RESULT_MS: u64 = 7000;

const HINT: &str = "Proposer une partie d'échecs : croix directionnelle droite (ou F11)";
const CONTROLS: &str = "Croix ou stick gauche : déplacer le curseur. A : prendre puis poser une pièce. B : reposer. Y deux fois : abandonner.";

struct Config {
    accept_percent: u64,
    reach_m: f32,
    friendly: bool,
    base_ms: u64,
    increment_ms: u64,
    board_side: board::Side,
    board_width: f32,
    board_margin: f32,
    /// The opponent is Maia when it is installed (the built-in opponent otherwise).
    maia: bool,
    debug: bool,
}

/// A game being played.
struct Play {
    m: Match,
    /// Maia, while it plays the opponent's moves.
    engine: Option<Engine>,
    ped: ScriptHandle,
    screen: board::Screen,
    hold_at: u64,
    /// Where the opponent stood when the game began, and the task that keeps it there.
    spot: Vec3,
    hold: Task,
    hold_status: TaskStatus,
    /// The opponent wandered off and is walking back to its spot.
    returning: bool,
    /// When it may next be calmed or sent back, and since when it has been off its spot.
    calm_at: u64,
    away_since: Option<u64>,
    /// How many times it had to be calmed or brought back (for the log).
    recoveries: u32,
    /// The direction being held (an index into [`DIRECTIONS`]) and when it next moves the cursor.
    repeat: Option<(usize, u64)>,
    /// Both players' health when last looked at: a drop calls the game off.
    ped_health: i32,
    my_health: i32,
    warned_unblocked: bool,
}

enum Phase {
    /// Nobody asked.
    Idle,
    /// A pedestrian was asked and has not answered yet.
    Asked { ped: ScriptHandle, at: u64, hurried: bool },
    Playing(Box<Play>),
    /// The game is over and its last position still shown.
    Finished { play: Box<Play>, until: u64 },
    /// An answer was just given, or a game just ended.
    Cooldown { until: u64 },
}

/// Why a game stops.
enum Stop {
    Ended(Ending),
    CalledOff(&'static str),
}

struct State {
    cfg: Config,
    phase: Phase,
    input: input::Input,
    assets: board::Assets,
    /// The context control was down on the last tick (for edge detection).
    context_was_down: bool,
    /// F11 was pressed since the last tick.
    key_asked: bool,
    /// The hint is up, and until when it stays without a pedestrian aimed at.
    hinting: bool,
    hint_until: u64,
    /// The address of the last pedestrian who refused, and when.
    refused: Option<(usize, u64)>,
    /// The group a pedestrian goes back to after the encounter, if the game has it.
    civilians: Option<RelationshipGroup>,
    /// The game's timer when last read, and when it last moved (to notice the pause menu).
    timer: u64,
    timer_moved: u64,
    started: bool,
    debug_at: u64,
    /// The longest gap between two ticks since the last debug line.
    gap_max: u64,
    ticks: u32,
    tick_prev: u64,
    debug_held: u32,
}

zrox::register!(register);

fn register(m: &mut Mod) {
    m.author("LarpChess");
    m.description("LarpChess: challenge almost any pedestrian to a game of chess.");

    let number = |m: &Mod, key: &str, default: f32| m.setting(key).and_then(|s| s.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(default);
    let cfg = Config {
        accept_percent: m.setting_u64("accept_percent").unwrap_or(60).min(100),
        reach_m: number(m, "reach_m", 4.5).clamp(1.5, 10.0),
        friendly: m.setting_bool("friendly").unwrap_or(true),
        base_ms: m.setting_u64("minutes").unwrap_or(10).clamp(1, 90) * 60_000,
        increment_ms: m.setting_u64("increment_s").unwrap_or(1).min(60) * 1000,
        board_side: match m.setting("board_side").map(|s| s.trim().trim_matches('"')) {
                Some("left") => board::Side::Left,
                Some("center" | "centre") => board::Side::Centre,
                _ => board::Side::Right,
            },
        board_width: number(m, "board_width", 36.0).clamp(20.0, 45.0),
        board_margin: number(m, "board_margin", 20.0).clamp(0.0, 150.0),
        maia: m.setting_bool("maia").unwrap_or(true),
        debug: m.setting_bool("debug").unwrap_or(false),
    };
    let state = Rc::new(RefCell::new(State {
        cfg,
        phase: Phase::Idle,
        input: input::Input::new(),
        assets: board::Assets::new(),
        context_was_down: false,
        key_asked: false,
        hinting: false,
        hint_until: 0,
        refused: None,
        civilians: None,
        timer: 0,
        timer_moved: 0,
        started: false,
        debug_at: 0,
        gap_max: 0,
        ticks: 0,
        tick_prev: 0,
        debug_held: 0,
    }));

    let s = state.clone();
    m.action("propose_chess", Key::F11, move |_| {
        s.borrow_mut().key_asked = true;
        Ok(())
    });

    m.on_start(move |g| {
        let s = state.clone();
        g.every(TICK_MS, move |g| {
            // An error on one tick (a pedestrian gone, a loading screen) must not stop the mod.
            if let Err(e) = tick(g, &mut s.borrow_mut()) {
                zrox::log!("larp_chess: {e:?}");
            }
            Ok(Flow::Continue)
        });
        zrox::log!("larp_chess 0.2.1 started");
        Ok(())
    });
}

fn tick(g: &Game<'_>, s: &mut State) -> Result<()> {
    let now = g.now_ms();
    if !s.started {
        s.started = true;
        // Where a pedestrian made a friend for the encounter is put back afterwards.
        s.civilians = ["CIVMALE", "CIVFEMALE"].into_iter().map(RelationshipGroup::from_name).find(|group| g.has_relationship_group(*group));
        zrox::log!("larp_chess: civilian group {}", if s.civilians.is_some() { "found" } else { "not found (a befriended pedestrian stays a friend)" });
    }
    gamepad::install();
    s.assets.step(g, now);
    let frame = s.input.poll(now);
    let timer = zrox::commands::game_timer(g) as u64;
    if timer != s.timer {
        s.timer = timer;
        s.timer_moved = now;
    }
    let paused = now.saturating_sub(s.timer_moved) >= PAUSE_AFTER_MS;
    let key_asked = core::mem::take(&mut s.key_asked);

    if s.cfg.debug {
        s.gap_max = s.gap_max.max(now.saturating_sub(s.tick_prev));
        s.tick_prev = now;
        s.ticks += 1;
        if frame.held != s.debug_held {
            s.debug_held = frame.held;
            zrox::log!("larp_chess debug: held={:#06x} (from the game's readings: {})", frame.held, frame.hooked);
        }
        if now.saturating_sub(s.debug_at) >= 10_000 {
            s.debug_at = now;
            zrox::log!("larp_chess debug: {} ticks in 10 s, longest gap {} ms, paused={paused}, textures ready={}", s.ticks, s.gap_max, s.assets.ready());
            s.gap_max = 0;
            s.ticks = 0;
        }
    }

    let phase = core::mem::replace(&mut s.phase, Phase::Idle);
    s.phase = match phase {
        Phase::Idle => idle(g, s, now, &frame, key_asked)?,
        Phase::Asked { ped, at, hurried } => {
            if now.saturating_sub(at) >= ANSWER_AFTER_MS {
                answer(g, s, ped, hurried, now)?
            } else {
                Phase::Asked { ped, at, hurried }
            }
        }
        Phase::Playing(play) => playing(g, s, play, now, &frame, paused),
        Phase::Finished { mut play, until } => {
            if now >= until {
                play.screen.hide(g);
                release(g, s, play.ped);
                Phase::Cooldown { until: now + COOLDOWN_MS }
            } else {
                Phase::Finished { play, until }
            }
        }
        Phase::Cooldown { until } => {
            if now >= until {
                Phase::Idle
            } else {
                Phase::Cooldown { until }
            }
        }
    };
    Ok(())
}

fn idle(g: &Game<'_>, s: &mut State, now: u64, frame: &input::Frame, key_asked: bool) -> Result<Phase> {
    let context_down = controls::pressed(g, controls::CONTEXT);
    let context_asked = (context_down && !s.context_was_down) || frame.pressed(bits::RIGHT);
    s.context_was_down = context_down;
    if s.hinting && now >= s.hint_until {
        s.hinting = false;
        let _ = g.clear_help_text();
    }

    // The aim camera only comes up with a weapon in hand, so the trigger itself counts too:
    // empty-handed, LT focuses on a pedestrian without an aim camera.
    let aiming = g.is_aiming() || frame.held(bits::LT) || controls::pressed(g, controls::AIM);
    // F11 asks whoever stands in the middle of the view, aiming or not.
    let asked = key_asked || (aiming && context_asked);
    if !aiming && !key_asked {
        return Ok(Phase::Idle);
    }

    let me = g.player()?;
    let on_foot = me.vehicle()?.is_none();
    let (target, scan) = if on_foot { aimed_ped(g, me.position()?, s.cfg.reach_m) } else { (None, Scan::default()) };
    if s.cfg.debug && asked {
        zrox::log!("larp_chess debug: asked (f11={key_asked}) on_foot={on_foot} target={} {scan:?}", target.is_some());
    }
    let Some(ped) = target else {
        if key_asked {
            let why = if !on_foot {
                "LarpChess : descends du véhicule pour proposer une partie."
            } else if scan.near == 0 {
                "LarpChess : personne à portée. Approche-toi d'un passant."
            } else if scan.in_view == 0 {
                "LarpChess : aucun passant devant toi. Tourne la caméra vers lui."
            } else {
                "LarpChess : ce passant ne peut pas jouer (en véhicule ou personnage de mission)."
            };
            g.notify(why)?;
        }
        return Ok(Phase::Idle);
    };

    if !asked {
        // Shown once and left up while the pedestrian stays aimed at: the game queues help texts
        // one after the other, so showing it again and again would leave a pile of them.
        s.hint_until = now + HINT_KEEP_MS;
        if !s.hinting {
            s.hinting = true;
            g.help_text_until_cleared(HINT)?;
        }
        return Ok(Phase::Idle);
    }

    // Read before the pedestrian is told to stop.
    let hurried = ped.speed().unwrap_or(0.0) > HURRY_SPEED;
    let handle = ped.handle()?;
    if s.cfg.friendly {
        // Before anything else: a friend doesn't cower or square up for being aimed at.
        if let Err(e) = ped.set_relationship_group(RelationshipGroup::PLAYER) {
            zrox::log!("larp_chess: the pedestrian couldn't be made a friend: {e:?}");
        }
    }
    // The pedestrian's own tasks are left alone (dropping them at once startles it): turning to
    // the player takes their place.
    ped.face(&me.entity(), Some((ANSWER_AFTER_MS + 6000) as u32))?;
    s.hinting = false;
    say(g, "Tu proposes : « Une petite partie d'échecs ? »", ANSWER_AFTER_MS as u32);
    Ok(Phase::Asked { ped: handle, at: now, hurried })
}

/// The pedestrian the player looks at: on foot, part of the ambient world, within `reach` metres
/// and closest to the middle of the view.
fn aimed_ped<'g>(g: &'g Game<'_>, from: Vec3, reach: f32) -> (Option<Ped<'g>>, Scan) {
    let mut scan = Scan::default();
    let look = look_direction(g.gameplay_camera().rotation);
    // Only the horizontal direction counts: the camera sits above and behind the player.
    let Some(look) = flat_unit(look) else {
        return (None, scan);
    };
    let mut best: Option<(f32, Ped<'g>)> = None;
    for ped in g.peds_near(from, reach) {
        scan.near += 1;
        if !ped.is_alive() || ped.death_state().map_or(true, |d| d.is_dead()) {
            scan.dead += 1;
            continue;
        }
        let Ok(at) = ped.position() else { continue };
        let Some(to) = flat_unit(at - from) else { continue };
        let cos = to.dot(look);
        if cos > scan.best_cos {
            scan.best_cos = cos;
        }
        if cos < AIM_COS {
            continue;
        }
        scan.in_view += 1;
        if !ped.is_ambient().unwrap_or(false) {
            scan.not_ambient += 1;
            continue;
        }
        if ped.vehicle().map_or(true, |v| v.is_some()) {
            scan.in_vehicle += 1;
            continue;
        }
        if best.as_ref().map_or(true, |(b, _)| cos > *b) {
            best = Some((cos, ped));
        }
    }
    (best.map(|(_, ped)| ped), scan)
}

/// What a look around for a pedestrian found, for the hint to the player and the debug log.
#[derive(Debug)]
struct Scan {
    /// Pedestrians within reach.
    near: u32,
    dead: u32,
    /// Alive and close enough to the middle of the view.
    in_view: u32,
    /// In view but not part of the ambient world (a mission's).
    not_ambient: u32,
    /// In view but in a vehicle.
    in_vehicle: u32,
    /// The best alignment with the view among the living (1.0 = dead centre).
    best_cos: f32,
}

impl Default for Scan {
    fn default() -> Self {
        Self { near: 0, dead: 0, in_view: 0, not_ambient: 0, in_vehicle: 0, best_cos: -1.0 }
    }
}

fn flat_unit(v: Vec3) -> Option<Vec3> {
    let flat = Vec3::new(v.x, v.y, 0.0);
    let len = flat.length();
    (len > 0.05).then(|| flat * (1.0 / len))
}

fn answer(g: &Game<'_>, s: &mut State, handle: ScriptHandle, hurried: bool, now: u64) -> Result<Phase> {
    let cooldown = Phase::Cooldown { until: now + COOLDOWN_MS };
    let Some(ped) = g.ped_from_handle(handle).filter(|p| p.is_alive()) else {
        // Gone in the meantime: nothing to say.
        return Ok(cooldown);
    };
    let address = ped.address();
    let me = g.player()?;
    let wanted = me.wanted_level().unwrap_or(0) > 0;
    let armed = me.is_armed().unwrap_or(false);
    let remembered = s.refused.is_some_and(|(who, when)| who == address && now.saturating_sub(when) < REFUSAL_MEMORY_MS);

    let (yes, line) = if remembered {
        (false, "« Je t'ai déjà dit non. »")
    } else if armed {
        (false, "« Range ça d'abord ! »")
    } else if wanted {
        (false, "« Avec les flics à tes trousses ? Non merci. »")
    } else if hurried {
        (false, "« Désolé, je suis pressé. »")
    } else if roll(address, now) < s.cfg.accept_percent {
        (true, "« Avec plaisir ! »")
    } else {
        (false, "« Non merci, pas maintenant. »")
    };
    zrox::log!("larp_chess: asked ped {address:#x}: {} ({line})", if yes { "yes" } else { "no" });

    if !yes {
        s.refused = Some((address, now));
        // Said twice over: the notification stays a while, the box at the top is seen at once.
        g.notify(&format!("Le passant refuse : {line}"))?;
        say(g, &format!("Refusé. {line}"), 3500);
        if armed {
            ped.flee_from(&me.entity())?;
            restore_group(s, &ped);
        } else {
            release(g, s, handle);
        }
        return Ok(cooldown);
    }
    if !s.assets.ready() {
        g.notify("LarpChess : le passant accepte, mais l'échiquier n'est pas prêt. Réessaie dans un instant (sinon voir zrox.log).")?;
        zrox::log!("larp_chess: accepted but the textures are not ready (failed={})", s.assets.failed());
        release(g, s, handle);
        return Ok(cooldown);
    }

    // Who plays white and how carefully the pedestrian plays are its own, and stay the same.
    let trait_of = roll(address, 0x00C0_FFEE);
    let player_white = roll(address, now) % 2 == 0;
    let strength = (trait_of % maia::STRENGTHS as u64) as u32;
    let rating = maia::LOWEST + strength * maia::STEP;
    let level = 2 + strength as u8;
    // Maia plays the pedestrian when it is there; the built-in opponent otherwise, and from then
    // on should Maia fail in the middle of the game.
    let engine = if s.cfg.maia {
        match maia::start(rating, now) {
            Ok(engine) => Some(engine),
            Err(e) => {
                zrox::log!("larp_chess: no Maia ({e}): the built-in opponent plays");
                None
            }
        }
    } else {
        None
    };
    let seed = (address as u64) ^ now.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let hold = ped.face(&me.entity(), None)?;
    let mut m = Match::new(player_white, level, seed, s.cfg.base_ms, s.cfg.increment_ms);
    m.set_engine(engine.is_some());
    let mut play = Box::new(Play {
        m,
        engine,
        ped: handle,
        screen: board::Screen::new(board::Layout::placed(s.cfg.board_side, s.cfg.board_width, s.cfg.board_margin)),
        hold_at: now + HOLD_EVERY_MS,
        spot: ped.position()?,
        hold,
        hold_status: hold.status(g),
        returning: false,
        calm_at: 0,
        away_since: None,
        recoveries: 0,
        repeat: None,
        ped_health: ped.health().unwrap_or(0),
        my_health: me.health().unwrap_or(0),
        warned_unblocked: false,
    });
    if let Err(e) = play.screen.show(g, &s.assets, &play.m) {
        play.screen.hide(g);
        zrox::log!("larp_chess: the board can't be shown: {e:?}");
        g.notify("LarpChess : l'échiquier n'a pas pu être affiché (voir zrox.log).")?;
        release(g, s, handle);
        return Ok(cooldown);
    }
    let colour = if player_white { "les blancs : à toi de commencer" } else { "les noirs : ton adversaire commence" };
    let strength = if play.engine.is_some() { format!(" Son niveau : environ {rating} Elo.") } else { alloc::string::String::new() };
    g.notify(&format!(
        "Le passant accepte : {line} Tu as {colour}. Cadence {} min + {} s.{strength}",
        s.cfg.base_ms / 60_000,
        s.cfg.increment_ms / 1000
    ))?;
    say(g, CONTROLS, 12_000);
    let colour = if player_white { "white" } else { "black" };
    if play.engine.is_some() {
        zrox::log!("larp_chess: game started, player {colour} against Maia {rating}");
    } else {
        zrox::log!("larp_chess: game started, player {colour} against the built-in opponent, level {level}");
    }
    Ok(Phase::Playing(play))
}

/// Lets the pedestrian go back to its own business.
fn release(g: &Game<'_>, s: &State, handle: ScriptHandle) {
    let Some(ped) = g.ped_from_handle(handle).filter(|p| p.is_alive()) else { return };
    restore_group(s, &ped);
    if let Err(e) = ped.wander() {
        zrox::log!("larp_chess: the pedestrian couldn't be sent on its way: {e:?}");
    }
}

fn restore_group(s: &State, ped: &Ped<'_>) {
    if let (true, Some(group)) = (s.cfg.friendly, s.civilians) {
        let _ = ped.set_relationship_group(group);
    }
}

/// The directions, each with the buttons that mean it.
const DIRECTIONS: [(u32, Button); 4] = [
    (bits::UP | bits::STICK_UP, Button::Up),
    (bits::DOWN | bits::STICK_DOWN, Button::Down),
    (bits::LEFT | bits::STICK_LEFT, Button::Left),
    (bits::RIGHT | bits::STICK_RIGHT, Button::Right),
];

fn playing(g: &Game<'_>, s: &mut State, mut play: Box<Play>, now: u64, frame: &input::Frame, paused: bool) -> Phase {
    if paused {
        // The pause menu, a loading screen: the controller is the game's, and time stands still.
        gamepad::block(false);
        return Phase::Playing(play);
    }
    let stop = match step(g, s, &mut play, now, frame) {
        Ok(None) => return Phase::Playing(play),
        Ok(Some(stop)) => stop,
        Err(e) => {
            zrox::log!("larp_chess: game called off: {e:?}");
            Stop::CalledOff("LarpChess : partie interrompue (voir zrox.log).")
        }
    };
    gamepad::block(false);
    // Maia is not needed any more: it stops here.
    play.engine = None;
    let _ = g.clear_help_text();
    match stop {
        Stop::CalledOff(why) => {
            zrox::log!("larp_chess: game called off: {why}");
            play.screen.hide(g);
            let _ = g.notify(why);
            release(g, s, play.ped);
            Phase::Cooldown { until: now + COOLDOWN_MS }
        }
        Stop::Ended(ending) => {
            let (title, text, line) = result_words(ending);
            zrox::log!("larp_chess: game over: {ending:?}");
            // The last position, without the cursor.
            let _ = play.screen.show(g, &s.assets, &play.m);
            let _ = g.big_message(title, text, 5.0);
            let _ = g.notify(&format!("{title} : {text}. Le passant : {line}"));
            Phase::Finished { play, until: now + RESULT_MS }
        }
    }
}

/// One tick of a game. `Ok(Some(_))`: the game stops.
fn step(g: &Game<'_>, s: &State, play: &mut Play, now: u64, frame: &input::Frame) -> Result<Option<Stop>> {
    let me = g.player()?;
    let Some(ped) = g.ped_from_handle(play.ped).filter(|p| p.is_alive()) else {
        return Ok(Some(Stop::CalledOff("Ton adversaire n'est plus là : partie interrompue.")));
    };
    if ped.death_state()?.is_dead() {
        return Ok(Some(Stop::CalledOff("Ton adversaire est mort : partie interrompue.")));
    }
    // Either player hurt: this is no time for chess.
    let (ped_health, my_health) = (ped.health()?, me.health()?);
    if ped_health < play.ped_health {
        return Ok(Some(Stop::CalledOff("Ton adversaire est attaqué : partie interrompue.")));
    }
    if my_health < play.my_health {
        return Ok(Some(Stop::CalledOff("Tu es attaqué : partie interrompue.")));
    }
    (play.ped_health, play.my_health) = (ped_health, my_health);
    if let Some(stop) = keep_opponent(g, play, &ped, &me, now)? {
        return Ok(Some(stop));
    }

    // The character stands still while the player plays: the controller is the board's.
    gamepad::block(true);
    if !frame.hooked && !play.warned_unblocked {
        play.warned_unblocked = true;
        let _ = g.notify("LarpChess : la manette n'a pas pu être réservée à l'échiquier, ton personnage bouge aussi.");
    }

    // The game's own time: it stands still in the pause menu, and so do the clocks.
    let time = s.timer;
    let mut held_direction = false;
    for (i, (mask, button)) in DIRECTIONS.iter().enumerate() {
        if frame.pressed & mask != 0 {
            play.repeat = Some((i, now + REPEAT_FIRST_MS));
            play.m.press(*button, time);
        } else if frame.held & mask != 0 && play.repeat.is_some_and(|(held, at)| held == i && now >= at) {
            play.repeat = Some((i, now + REPEAT_NEXT_MS));
            play.m.press(*button, time);
        }
        held_direction |= frame.held & mask != 0;
    }
    if !held_direction {
        play.repeat = None;
    }
    let mut ending = None;
    for (bit, button) in [(bits::A, Button::Confirm), (bits::B, Button::Cancel), (bits::Y, Button::Resign)] {
        if frame.pressed(bit) {
            if let Some(event) = play.m.press(button, time) {
                ending = ending.or(tell(g, play, event));
            }
        }
    }
    ask_maia(s, play, now);
    if let Some(event) = play.m.tick(time) {
        ending = ending.or(tell(g, play, event));
    }
    if let Some(ending) = ending {
        return Ok(Some(Stop::Ended(ending)));
    }
    play.screen.show(g, &s.assets, &play.m)?;
    Ok(None)
}

/// Keeps the opponent at the board. The game's pedestrians lose patience with someone standing in
/// front of them (they grumble, then walk off); a script task alone doesn't stop that. So the
/// opponent is watched: when its task is pushed aside by a reaction, or it leaves its spot, what
/// it is doing is dropped, it is walked back and turned to the player again. One that runs is
/// fleeing something real and is let go. `Ok(Some(_))`: the game stops.
fn keep_opponent(g: &Game<'_>, play: &mut Play, ped: &Ped<'_>, me: &Ped<'_>, now: u64) -> Result<Option<Stop>> {
    let at = ped.position()?;
    let off_spot = at.distance(play.spot);
    let speed = ped.speed().unwrap_or(0.0);
    let status = play.hold.status(g);
    if status != play.hold_status {
        zrox::log!("larp_chess: opponent's task {:?} -> {status:?} ({off_spot:.1} m off its spot, {speed:.1} m/s, returning={})", play.hold_status, play.returning);
        play.hold_status = status;
    }

    if speed > FLEE_SPEED {
        return Ok(Some(Stop::CalledOff("Ton adversaire s'enfuit : partie interrompue.")));
    }
    if off_spot > BACK_M {
        let since = *play.away_since.get_or_insert(now);
        if off_spot > LEAVE_M || now.saturating_sub(since) > AWAY_MAX_MS {
            return Ok(Some(Stop::CalledOff("Ton adversaire est parti : partie interrompue.")));
        }
    } else {
        play.away_since = None;
    }

    let may_act = now >= play.calm_at;
    let act = |play: &mut Play, why: &str| {
        play.calm_at = now + CALM_EVERY_MS;
        play.recoveries += 1;
        zrox::log!("larp_chess: opponent {why} ({off_spot:.1} m off its spot, {speed:.1} m/s, task {status:?}): recovery {}", play.recoveries);
    };
    if play.returning {
        // Back, or as close as the walk brought it: that is its spot from now on.
        if off_spot <= BACK_M || (!status.is_active() && off_spot <= DRIFT_M) {
            play.spot = at;
            play.away_since = None;
            play.returning = false;
            play.hold = ped.face(&me.entity(), None)?;
            play.hold_at = now + HOLD_EVERY_MS;
            zrox::log!("larp_chess: opponent back at its spot");
        } else if may_act && !status.is_active() {
            // The walk back ended short of the spot, or was pushed aside: once more.
            act(play, "still away");
            ped.clear_tasks()?;
            play.hold = ped.go_to(play.spot, Gait::Walk)?;
        }
    } else if off_spot > DRIFT_M {
        if may_act {
            act(play, "is leaving");
            say(g, "Ton adversaire s'impatiente… il revient.", 2500);
            ped.clear_tasks()?;
            play.hold = ped.go_to(play.spot, Gait::Walk)?;
            play.returning = true;
        }
    } else if status == TaskStatus::Paused {
        // Something took its attention: back to the board before it walks off.
        if may_act {
            act(play, "is distracted");
            ped.clear_tasks()?;
            play.hold = ped.face(&me.entity(), None)?;
            play.hold_at = now + HOLD_EVERY_MS;
        }
    } else if !status.is_active() || now >= play.hold_at {
        // The task ran out (the game ends an endless one after a while), or just to be sure.
        play.hold = ped.face(&me.entity(), None)?;
        play.hold_at = now + HOLD_EVERY_MS;
    }
    play.hold_status = play.hold.status(g);
    Ok(None)
}

/// Lets Maia choose the opponent's move when one is wanted, and hears what it has to say
/// meanwhile. Should it fail, the built-in opponent finishes the game.
fn ask_maia(s: &State, play: &mut Play, now: u64) {
    let Some(engine) = play.engine.as_mut() else { return };
    let heard = if play.m.awaiting() {
        let draw = mix(play.m.moves().len(), now) >> 16;
        match engine.choose(play.m.moves(), play.m.position(), now, draw) {
            Ok(Some(choice)) => {
                play.m.supply(choice.m);
                if s.cfg.debug {
                    let which = if choice.first { "the move people play most" } else { "not the move people play most" };
                    zrox::log!("larp_chess debug: Maia chose {which} ({}.{:02} %)", choice.share / 100, choice.share % 100);
                }
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        }
    } else {
        engine.listen(now)
    };
    for note in engine.notes() {
        if s.cfg.debug {
            zrox::log!("larp_chess debug: Maia says: {note}");
        }
    }
    if let Err(e) = heard {
        zrox::log!("larp_chess: Maia is gone ({e}): the built-in opponent takes over");
        play.m.set_engine(false);
        play.engine = None;
    }
}

/// Tells the player what just happened; returns the game's end if that is what happened.
fn tell(g: &Game<'_>, play: &Play, event: Event) -> Option<Ending> {
    let say = |text: &str, ms: u32| say(g, text, ms);
    match event {
        Event::PlayerMoved { check, .. } | Event::OpponentMoved { check, .. } => {
            let by_player = matches!(event, Event::PlayerMoved { .. });
            if let Some(m) = play.m.last_move() {
                let mut uci = [0u8; 5];
                let n = m.write_uci(&mut uci);
                zrox::log!("larp_chess: {} plays {}", if by_player { "player" } else { "opponent" }, core::str::from_utf8(&uci[..n]).unwrap_or("?"));
            }
            match (by_player, check) {
                (true, true) => say("Échec au roi adverse !", 2500),
                (true, false) => say("Ton adversaire réfléchit…", 2000),
                (false, true) => say("Échec ! Ton roi est attaqué. À toi de jouer.", 3500),
                (false, false) => say("À toi de jouer.", 2000),
            }
        }
        Event::NotYourTurn => say("Ton adversaire réfléchit…", 1500),
        Event::CannotDoThat => say("Coup impossible ici.", 1200),
        Event::ResignAsked => say("Abandonner la partie ? Appuie encore sur Y pour confirmer.", 4000),
        Event::Ended(ending) => return Some(ending),
        Event::Cursor | Event::PickedUp | Event::PutBack => {}
    }
    None
}

/// The banner's title and text for a result, and what the pedestrian says.
fn result_words(ending: Ending) -> (&'static str, &'static str, &'static str) {
    match ending {
        Ending::PlayerWon(Reason::Checkmate) => ("Échec et mat", "Tu as gagné la partie", "« Bien joué, je ne l'avais pas vu venir. »"),
        Ending::PlayerWon(Reason::Time) => ("Victoire au temps", "Ton adversaire n'a plus de temps", "« J'ai trop réfléchi… bien joué. »"),
        Ending::PlayerWon(_) => ("Victoire", "Tu as gagné la partie", "« Bien joué. »"),
        Ending::PlayerLost(Reason::Checkmate) => ("Échec et mat", "Tu as perdu la partie", "« Merci pour la partie ! »"),
        Ending::PlayerLost(Reason::Time) => ("Temps écoulé", "Tu as perdu au temps", "« La pendule ne pardonne pas. »"),
        Ending::PlayerLost(_) => ("Abandon", "Tu as abandonné la partie", "« Une autre fois, peut-être. »"),
        Ending::Draw(Reason::Stalemate) => ("Partie nulle", "Pat : plus aucun coup possible", "« Personne ne gagne aujourd'hui. »"),
        Ending::Draw(Reason::Repetition) => ("Partie nulle", "Même position répétée trois fois", "« On tourne en rond. »"),
        Ending::Draw(Reason::FiftyMoves) => ("Partie nulle", "Règle des cinquante coups", "« Personne ne gagne aujourd'hui. »"),
        Ending::Draw(_) => ("Partie nulle", "Plus assez de pièces pour mater", "« Personne ne gagne aujourd'hui. »"),
    }
}

/// Shows `text` in the box at the top left for `ms`, in place of whatever is there or waiting
/// (the game shows help texts one after the other otherwise).
fn say(g: &Game<'_>, text: &str, ms: u32) {
    let _ = g.clear_help_text();
    let _ = g.help_text(text, ms);
}

/// A number from 0 to 99 that differs from one pedestrian and one moment to the next.
fn roll(address: usize, now: u64) -> u64 {
    mix(address, now) % 100
}

/// Any number, that differs from one pedestrian and one moment to the next.
fn mix(address: usize, now: u64) -> u64 {
    let mut x = (address as u64) ^ now.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x
}
