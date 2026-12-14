//! LarpChess: ask a pedestrian for a game of chess, and play it.
//!
//! Aim (LT) at a pedestrian within a few metres and press D-pad right: the pedestrian turns to
//! the player and answers yes or no. On a yes a board comes up on screen and the game starts, 10
//! minutes plus 1 second a move by default, against Maia at the pedestrian's own strength (or a
//! small built-in opponent where Maia is not installed). On the keyboard the same controls are
//! reached through Larp's own key bindings, which hand the game a controller.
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
//! * `maia`: `false` to always play the built-in opponent. Default true.
//! * `weakest`, `strongest`: the pedestrians' strengths go from one to the other (Elo, in
//!   hundreds from 600 to 1900). Default 600 and 1900.
//! * `prompt`: `true` adds a line, "CHESS" and the D-pad's right arm, to the game's list of what
//!   the buttons do while a pedestrian who can be asked is aimed at. Default true.
//! * `hint`: `true` says the same in the game's hint box. Default false.
//! * `resigns`: `false` and no opponent ever gives a lost game up. Default true.
//! * `stubborn_percent`: how many pedestrians in a hundred play a lost game on to the end whatever
//!   happens. Default 25.
//! * `subtitles`: `true` puts what a pedestrian says in the game's subtitles (seen only with the
//!   game's subtitles on) rather than in the hint box. Default false.
//! * `phone`: `true` and the player's character takes its phone out for the game, as if playing
//!   on it (the mod presses the game's own phone button), and puts it away afterwards. An
//!   experiment. Default false.
//! * `sore_losers`: `false` and no pedestrian attacks the player for having lost. Default true.
//! * `language`: `"en"` or `"fr"`, the language of the messages. Default English.
//! * `debug`: `true` writes what the mod sees to `zrox.log`. Default false.

#![no_std]

extern crate alloc;

mod board;
mod gamepad;
mod input;
mod maia;
mod notes;
mod pad;
mod text;

use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use core::cell::RefCell;

use gamepad::bits;
use larp_chess_core::engine::Engine;
use larp_chess_core::game::{Button, Ending, Event, Match};
use larp_chess_core::nerve::{ahead, Despair, Nerve};
use text::t;
use zrox::query::Hits;
use zrox::{controls, look_direction, Flow, Gait, Game, Mod, Ped, RelationshipGroup, Result, ScriptHandle, Task, TaskStatus, Vec3};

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
/// How long after it has turned to its opponent the player's character takes its phone out, and
/// how long the mod holds a button it presses for the player.
const PHONE_AFTER_MS: u64 = 500;
const PRESS_MS: u64 = 250;
/// How far from the player an opponent called back to it comes to stand (m).
const STAND_BY_M: f32 = 1.6;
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
/// How long what the pedestrian answers stays in the subtitles.
const REFUSAL_MS: u64 = 4000;
const ACCEPT_LINE_MS: u64 = 4000;
/// The last of a pedestrian's switches (config flags) the game has.
const LAST_SWITCH: u32 = 0x45B;
/// How often the game's movies are looked at for the log, away from any pedestrian.
const MOVIES_EVERY_MS: u64 = 2000;
/// How long after the result a pedestrian who takes it badly acts on it.
const PARTING_AFTER_MS: u64 = 2500;
/// Out of a hundred pedestrians who lose: so many attack the player, and so many (those
/// included) take it badly at all. Out of a hundred who win, so many gloat.
const FURIOUS_PERCENT: u64 = 15;
const SORE_PERCENT: u64 = 45;
const GLOATING_PERCENT: u64 = 40;
/// Someone this close over what is under them (m), and not moving, is sitting: measured in game,
/// 0.04 m over a bench sitting and 1.03 m over the ground standing. Where that can't be measured,
/// a pedestrian this much lower than the player is taken to sit (0.54 m was measured).
const SEATED_UNDER_M: f32 = 0.55;
const SEATED_LOWER_M: f32 = 0.3;
const SEATED_SPEED: f32 = 0.3;
/// How far down the ground is looked for under a pedestrian (m).
const GROUND_REACH_M: f32 = 3.0;
/// A sitting opponent this far from where it sat (m) has got up.
const GOT_UP_M: f32 = 0.45;
/// How often the civilians' group is looked for until the game has it.
const CIVILIANS_EVERY_MS: u64 = 5000;
/// A walk back the pedestrian hasn't started after this long is asked for again.
const WALK_BACK_PATIENCE_MS: u64 = 4000;
/// How long the player's character is given to turn to its opponent when a game begins.
const TURN_TO_OPPONENT_MS: u32 = 2500;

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
    /// The messages are in French rather than English.
    french: bool,
    /// Some pedestrians attack the player when they lose.
    sore_losers: bool,
    /// Opponents give lost games up, but for this many in a hundred who never do.
    resigns: bool,
    stubborn_percent: u64,
    /// What a pedestrian says goes to the game's subtitles rather than to the hint box.
    subtitles: bool,
    /// The player's character takes its phone out for the game.
    phone: bool,
    /// Aiming at a pedestrian who can be asked shows how to ask: in the hint box, and as a line
    /// in the game's list of what the buttons do.
    hint: bool,
    prompt: bool,
    /// The weakest and the strongest pedestrian (Elo, multiples of a hundred).
    weakest: u32,
    strongest: u32,
    debug: bool,
}

/// A game being played.
struct Play {
    m: Match,
    /// Maia, while it plays the opponent's moves.
    engine: Option<Engine>,
    ped: ScriptHandle,
    /// What tells this pedestrian from the others (its temper comes from it).
    ped_address: usize,
    screen: board::Screen,
    hold_at: u64,
    /// Where the opponent stood when the game began, and the task that keeps it there.
    spot: Vec3,
    hold: Option<Task>,
    /// What it takes for this opponent to give a lost game up (`None`: it never does), and how
    /// many hopeless turns it has had.
    nerve: Option<Nerve>,
    despair: Despair,
    hold_status: TaskStatus,
    /// What the opponent does about the result, and when; and whether it has gone its own way
    /// since (it is not sent on its way again).
    parting: Option<(u64, Parting)>,
    gone: bool,
    /// The opponent was sitting when asked and is left as it is, with no task, until it gets up.
    seated: bool,
    /// The opponent wandered off and is walking back to its spot.
    returning: bool,
    /// Its spot is the seat it got up from: no place to walk back to (a walk there was seen never
    /// to start, the pedestrian going its own way meanwhile).
    spot_is_seat: bool,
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
    /// When the player's character is to take its phone out (`None`: not, or done), and whether
    /// it has.
    phone_at: Option<u64>,
    phone_out: bool,
    /// The task that turned the player's character to its opponent when the game began.
    turn: Option<Task>,
}

enum Phase {
    /// Nobody asked.
    Idle,
    /// A pedestrian was asked and has not answered yet.
    Asked { ped: ScriptHandle, at: u64, hurried: bool, seated: bool },
    Playing(Box<Play>),
    /// The game is over and its last position still shown.
    Finished { play: Box<Play>, until: u64 },
    /// An answer was just given, or a game just ended.
    Cooldown { until: u64 },
}

/// Why a game stops.
/// How a pedestrian who takes a lost game badly leaves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parting {
    /// It goes for the player.
    Attack,
    /// It walks off without a word more.
    WalkOff,
}

enum Stop {
    Ended(Ending),
    CalledOff(&'static str),
    /// Called off by something that frightens the opponent: it runs from the player.
    Scared(&'static str),
}

struct State {
    cfg: Config,
    phase: Phase,
    input: input::Input,
    assets: board::Assets,
    /// The context control was down on the last tick (for edge detection).
    context_was_down: bool,
    /// Until when the hint stays up without a pedestrian aimed at.
    hint_until: u64,
    /// The address of the last pedestrian who refused, and when.
    refused: Option<(usize, u64)>,
    /// The group a pedestrian goes back to after the encounter, if the game has it.
    civilians: Option<RelationshipGroup>,
    /// When it is looked for next, and whether the game's groups were written to the log.
    civilians_at: u64,
    /// The mod's line in the game's list of what the buttons do, and whether this tick wants it.
    prompt: board::Prompt,
    prompt_wanted: bool,
    /// The game's movies as last written to the log, and when they are looked at next.
    movies: alloc::string::String,
    movies_at: u64,
    groups_logged: bool,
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
    // Whole hundreds within what there is, the weakest no stronger than the strongest.
    let rating = |m: &mut Mod, key: &str, default: u32| (m.setting_u64(key).map_or(default, |v| v.min(9999) as u32) / maia::STEP * maia::STEP).clamp(maia::WEAKEST, maia::STRONGEST);
    let weakest = rating(m, "weakest", maia::WEAKEST);
    let strongest = rating(m, "strongest", maia::STRONGEST).max(weakest);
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
        sore_losers: m.setting_bool("sore_losers").unwrap_or(true),
        resigns: m.setting_bool("resigns").unwrap_or(true),
        stubborn_percent: m.setting_u64("stubborn_percent").unwrap_or(25).min(100),
        subtitles: m.setting_bool("subtitles").unwrap_or(false),
        phone: m.setting_bool("phone").unwrap_or(false),
        hint: m.setting_bool("hint").unwrap_or(false),
        prompt: m.setting_bool("prompt").unwrap_or(true),
        weakest,
        strongest,
        french: m.setting("language").is_some_and(|s| s.trim().trim_matches('"').eq_ignore_ascii_case("fr")),
        debug: m.setting_bool("debug").unwrap_or(false),
    };
    text::set_french(cfg.french);
    let state = Rc::new(RefCell::new(State {
        cfg,
        phase: Phase::Idle,
        input: input::Input::new(),
        assets: board::Assets::new(),
        context_was_down: false,
        hint_until: 0,
        refused: None,
        civilians: None,
        civilians_at: 0,
        prompt: board::Prompt::new(),
        prompt_wanted: false,
        movies: alloc::string::String::new(),
        movies_at: 0,
        groups_logged: false,
        timer: 0,
        timer_moved: 0,
        started: false,
        debug_at: 0,
        gap_max: 0,
        ticks: 0,
        tick_prev: 0,
        debug_held: 0,
    }));

    m.on_start(move |g| {
        let s = state.clone();
        g.every(TICK_MS, move |g| {
            // An error on one tick (a pedestrian gone, a loading screen) must not stop the mod.
            let s = &mut *s.borrow_mut();
            if let Err(e) = tick(g, s) {
                zrox::log!("larp_chess: {e:?}");
            }
            // Whatever the tick came to: the line is up only while this tick asked for it.
            s.prompt.set(g, &s.assets, s.prompt_wanted);
            Ok(Flow::Continue)
        });
        zrox::log!("larp_chess 0.5.2 started");
        Ok(())
    });
}

fn tick(g: &Game<'_>, s: &mut State) -> Result<()> {
    let now = g.now_ms();
    s.prompt_wanted = false;
    if s.civilians.is_none() && now >= s.civilians_at {
        // Where a pedestrian made a friend for the encounter is put back afterwards. The game has
        // no groups yet when the mod starts (the world is still loading): looked for until found.
        s.civilians_at = now + CIVILIANS_EVERY_MS;
        s.civilians = ["CIV", "CIVMALE", "CIVFEMALE"].into_iter().map(RelationshipGroup::from_name).find(|group| g.has_relationship_group(*group));
        let groups = g.relationship_groups();
        if s.civilians.is_some() {
            zrox::log!("larp_chess: civilian group found ({} groups in the game)", groups.len());
        } else if !s.started {
            zrox::log!("larp_chess: civilian group not found yet ({} groups in the game)", groups.len());
        } else if s.cfg.debug && !groups.is_empty() && !s.groups_logged {
            // The game is up and has groups, none by the names tried: which ones, to find out.
            s.groups_logged = true;
            for some in groups.chunks(12) {
                let mut line = alloc::string::String::new();
                for group in some {
                    line.push_str(&format!(" {:08x}", group.hash()));
                }
                zrox::log!("larp_chess debug: civilian group not among the game's groups:{line}");
            }
        }
        s.started = true;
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
    notes::tick(g);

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

    if s.cfg.debug && matches!(s.phase, Phase::Idle) && now >= s.movies_at && !paused {
        s.movies_at = now + MOVIES_EVERY_MS;
        if now >= s.hint_until + MOVIES_EVERY_MS {
            log_movies(g, s, "not aiming");
        }
    }
    let phase = core::mem::replace(&mut s.phase, Phase::Idle);
    s.phase = match phase {
        Phase::Idle => idle(g, s, now, &frame)?,
        Phase::Asked { ped, at, hurried, seated } => {
            if now.saturating_sub(at) >= ANSWER_AFTER_MS {
                answer(g, s, ped, hurried, seated, now)?
            } else {
                Phase::Asked { ped, at, hurried, seated }
            }
        }
        Phase::Playing(play) => playing(g, s, play, now, &frame, paused),
        Phase::Finished { mut play, until } => {
            if play.parting.is_some_and(|(at, _)| now >= at) {
                part(g, s, &mut play);
            }
            if now >= until {
                play.screen.hide(g);
                if !play.gone {
                    release(g, s, play.ped, play.seated);
                }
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

fn idle(g: &Game<'_>, s: &mut State, now: u64, frame: &input::Frame) -> Result<Phase> {
    let context_down = controls::pressed(g, controls::CONTEXT);
    let context_asked = (context_down && !s.context_was_down) || frame.pressed(bits::RIGHT);
    s.context_was_down = context_down;
    if now >= s.hint_until {
        notes::release(g);
    }

    // The aim camera only comes up with a weapon in hand, so the trigger itself counts too:
    // empty-handed, LT focuses on a pedestrian without an aim camera.
    let aiming = g.is_aiming() || frame.held(bits::LT) || controls::pressed(g, controls::AIM);
    if !aiming {
        return Ok(Phase::Idle);
    }
    let asked = context_asked;

    let me = g.player()?;
    let on_foot = me.vehicle()?.is_none();
    let (target, scan) = if on_foot { aimed_ped(g, me.position()?, s.cfg.reach_m) } else { (None, Scan::default()) };
    if s.cfg.debug && asked {
        zrox::log!("larp_chess debug: asked on_foot={on_foot} target={} {scan:?}", target.is_some());
    }
    let Some(ped) = target else {
        return Ok(Phase::Idle);
    };

    if !asked {
        // Put up once and left up while the pedestrian stays aimed at.
        s.hint_until = now + HINT_KEEP_MS;
        if s.cfg.hint {
            notes::hold(g, t().hint);
        }
        s.prompt_wanted = s.cfg.prompt;
        if s.cfg.debug {
            // Which of the game's own movies are up while a pedestrian is aimed at: the one that
            // lists what the buttons do there is where a line of the mod's own would belong.
            log_movies(g, s, "aiming at a pedestrian");
        }
        return Ok(Phase::Idle);
    }

    // Read before the pedestrian is told to stop.
    let hurried = ped.speed().unwrap_or(0.0) > HURRY_SPEED;
    let seated = is_seated(g, &ped, &me);
    if s.cfg.debug {
        describe(g, &ped, &me, seated);
    }
    let handle = ped.handle()?;
    if s.cfg.friendly {
        // Before anything else: a friend doesn't cower or square up for being aimed at.
        if let Err(e) = ped.set_relationship_group(RelationshipGroup::PLAYER) {
            zrox::log!("larp_chess: the pedestrian couldn't be made a friend: {e:?}");
        }
    }
    // The pedestrian's own tasks are left alone (dropping them at once startles it): turning to
    // the player takes their place. One that sits is given nothing at all: any task gets it up.
    if !seated {
        ped.face(&me.entity(), Some((ANSWER_AFTER_MS + 6000) as u32))?;
    }
    notes::say(g, t().asking, ANSWER_AFTER_MS);
    Ok(Phase::Asked { ped: handle, at: now, hurried, seated })
}

/// How high a pedestrian is over what is under it (the ground, a bench): about a metre standing,
/// half of that or less sitting. `None` where the game can't tell.
fn over_ground(g: &Game<'_>, ped: &Ped<'_>) -> Option<f32> {
    let at = ped.position().ok()?;
    let below = Vec3::new(at.x, at.y, at.z - GROUND_REACH_M);
    let hit = g.raycast(at, below, Hits::MAP | Hits::OBJECTS, Some(&ped.entity())).ok()??;
    Some(at.z - hit.position.z)
}

/// Whether the player's character sits: still, and close over what is under it.
fn player_seated(g: &Game<'_>, me: &Ped<'_>) -> bool {
    me.speed().unwrap_or(1.0) <= SEATED_SPEED && over_ground(g, me).is_some_and(|h| h < SEATED_UNDER_M)
}

/// Whether a pedestrian sits (on a bench, a wall, the ground): still, and close over what is
/// under it. Where that can't be found, lower than the player by what a sitting pedestrian is on
/// level ground.
fn is_seated(g: &Game<'_>, ped: &Ped<'_>, me: &Ped<'_>) -> bool {
    if ped.speed().unwrap_or(1.0) > SEATED_SPEED {
        return false;
    }
    match over_ground(g, ped) {
        Some(its) => its < SEATED_UNDER_M,
        None => match (ped.position(), me.position()) {
            (Ok(at), Ok(mine)) => (SEATED_LOWER_M..0.8).contains(&(mine.z - at.z)),
            _ => false,
        },
    }
}

/// For the log: the game's own movies on screen, when they are not the ones last written down.
fn log_movies(g: &Game<'_>, s: &mut State, when: &str) {
    let mut names = alloc::string::String::new();
    for movie in g.game_movies() {
        names.push_str(&format!(" {}({})", movie.name, movie.order));
    }
    if names != s.movies {
        zrox::log!("larp_chess debug: the game's movies, {when}:{names}");
        s.movies = names;
    }
}

/// For the log: what the game says of a pedestrian the moment it is asked (how fast it moves, how
/// high it is next to the player, which of its switches are on). The switches have no names in
/// this game; comparing a pedestrian that sits with one that stands is how the one that means
/// "sitting" is looked for.
fn describe(g: &Game<'_>, ped: &Ped<'_>, me: &Ped<'_>, seated: bool) {
    let (Ok(at), Ok(mine)) = (ped.position(), me.position()) else { return };
    zrox::log!(
        "larp_chess debug: asked ped {:#x}: {:.2} m/s, {:.2} m away, {:+.2} m above the player; over the ground: it {:?}, the player {:?}; seated={seated}",
        ped.address(),
        ped.speed().unwrap_or(0.0),
        at.distance(mine),
        at.z - mine.z,
        over_ground(g, ped),
        over_ground(g, me)
    );
    let on: alloc::vec::Vec<u32> = (0..=LAST_SWITCH).filter(|&flag| ped.config_flag(flag).unwrap_or(false)).collect();
    for line in on.chunks(40) {
        let mut text = alloc::string::String::new();
        for flag in line {
            text.push_str(&format!(" {flag}"));
        }
        zrox::log!("larp_chess debug: asked ped {:#x} switches on:{text}", ped.address());
    }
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

fn answer(g: &Game<'_>, s: &mut State, handle: ScriptHandle, hurried: bool, seated: bool, now: u64) -> Result<Phase> {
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

    let answers = &t().answers;
    // What it says, and for a no what the player is told of the reason.
    let (line, refusal) = if remembered {
        (answers.again.0, Some(answers.again.1))
    } else if armed {
        (answers.armed.0, Some(answers.armed.1))
    } else if wanted {
        (answers.wanted.0, Some(answers.wanted.1))
    } else if hurried {
        (answers.hurry.0, Some(answers.hurry.1))
    } else if roll(address, now) < s.cfg.accept_percent {
        (answers.yes, None)
    } else {
        (answers.no.0, Some(answers.no.1))
    };
    let yes = refusal.is_none();
    zrox::log!("larp_chess: asked ped {address:#x}: {} ({line})", if yes { "yes" } else { "no" });

    if let Some(why) = refusal {
        s.refused = Some((address, now));
        // The pedestrian's own words, then the reason.
        let both = notes::spoken(g, s.cfg.subtitles, line, REFUSAL_MS, why);
        notes::say(g, &both, notes::reading_ms(&both));
        if armed {
            ped.flee_from(&me.entity())?;
            restore_group(s, &ped);
        } else {
            release(g, s, handle, seated);
        }
        return Ok(cooldown);
    }
    if !s.assets.ready() {
        notes::say(g, t().not_ready, notes::reading_ms(t().not_ready));
        zrox::log!("larp_chess: accepted but the textures are not ready (failed={})", s.assets.failed());
        release(g, s, handle, seated);
        return Ok(cooldown);
    }

    // Who plays white and how carefully the pedestrian plays are its own, and stay the same.
    let trait_of = roll(address, 0x00C0_FFEE);
    let player_white = roll(address, now) % 2 == 0;
    let strengths = (s.cfg.strongest - s.cfg.weakest) / maia::STEP + 1;
    let rating = s.cfg.weakest + (trait_of % strengths as u64) as u32 * maia::STEP;
    // The built-in opponent's care, should it play instead: 0 to 10, 2 where the networks begin.
    let level = if rating < 1100 { ((rating - maia::WEAKEST) / 250) as u8 } else { 2 + ((rating - 1100) / maia::STEP) as u8 };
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
    // One that sits plays from where it sits, as it is.
    let hold = if seated { None } else { Some(ped.face(&me.entity(), None)?) };
    // Face to face: the player's character turns to its opponent too, then stands as it is (the
    // controller is the board's for the whole game). Sitting, it is left sitting: turning would
    // get it up.
    let player_sits = player_seated(g, &me);
    let turn = if player_sits {
        None
    } else {
        match me.face(&ped.entity(), Some(TURN_TO_OPPONENT_MS)) {
            Ok(task) => Some(task),
            Err(e) => {
                zrox::log!("larp_chess: the player's character couldn't be turned to its opponent: {e:?}");
                None
            }
        }
    };
    let mut m = Match::new(player_white, level, seed, s.cfg.base_ms, s.cfg.increment_ms);
    m.set_engine(engine.is_some());
    let mut play = Box::new(Play {
        m,
        engine,
        ped: handle,
        ped_address: address,
        screen: board::Screen::new(board::placed(s.cfg.board_side, s.cfg.board_width, s.cfg.board_margin)),
        hold_at: now + HOLD_EVERY_MS,
        spot: ped.position()?,
        hold,
        // Whether it is one to play on to the end is its own, like its temper.
        nerve: (s.cfg.resigns && roll(address, 0x0057_0B0B) >= s.cfg.stubborn_percent).then(|| Nerve::of(rating)),
        despair: Despair::new(),
        hold_status: hold.map_or(TaskStatus::Done, |task| task.status(g)),
        seated,
        parting: None,
        gone: false,
        returning: false,
        spot_is_seat: false,
        calm_at: 0,
        away_since: None,
        recoveries: 0,
        repeat: None,
        ped_health: ped.health().unwrap_or(0),
        my_health: me.health().unwrap_or(0),
        warned_unblocked: false,
        // Once it has turned to its opponent.
        phone_at: s.cfg.phone.then_some(now + TURN_TO_OPPONENT_MS as u64 + PHONE_AFTER_MS),
        phone_out: false,
        turn,
    });
    if let Err(e) = play.screen.show(g, &s.assets, &play.m) {
        play.screen.hide(g);
        zrox::log!("larp_chess: the board can't be shown: {e:?}");
        notes::say(g, t().no_board, notes::reading_ms(t().no_board));
        release(g, s, handle, seated);
        return Ok(cooldown);
    }
    // What the pedestrian says, what the game is, then how to play it.
    let terms = text::accepted(player_white, s.cfg.base_ms / 60_000, s.cfg.increment_ms / 1000, play.engine.is_some().then_some(rating));
    let terms = notes::spoken(g, s.cfg.subtitles, line, ACCEPT_LINE_MS, &terms);
    notes::say(g, &terms, notes::reading_ms(&terms));
    notes::then(g, t().controls, notes::reading_ms(t().controls));
    let colour = if player_white { "white" } else { "black" };
    if play.engine.is_some() {
        zrox::log!("larp_chess: game started, player {colour} against Maia {rating}{}{}", if seated { ", opponent sitting" } else { "" }, if player_sits { ", player sitting" } else { "" });
    } else {
        zrox::log!("larp_chess: game started, player {colour} against the built-in opponent, level {level}");
    }
    Ok(Phase::Playing(play))
}

/// The pedestrian who takes the result badly acts on it: it goes for the player, or walks off.
fn part(g: &Game<'_>, s: &State, play: &mut Play) {
    let Some((_, how)) = play.parting.take() else { return };
    play.gone = true;
    let Some(ped) = g.ped_from_handle(play.ped).filter(|p| p.is_alive()) else { return };
    // No friend of the player's any more, in either case.
    restore_group(s, &ped);
    let done = match how {
        Parting::Attack => {
            notes::say(g, t().sore_loser, notes::reading_ms(t().sore_loser));
            g.player().and_then(|me| {
                ped.clear_tasks()?;
                ped.fight(&me).map(|_| ())
            })
        }
        Parting::WalkOff => ped.clear_tasks().and_then(|()| ped.wander().map(|_| ())),
    };
    match done {
        Ok(()) => zrox::log!("larp_chess: the opponent takes it badly: {how:?}"),
        Err(e) => zrox::log!("larp_chess: the opponent takes it badly ({how:?}), but couldn't act on it: {e:?}"),
    }
}

/// Lets the pedestrian go back to its own business. One that `stays` (it sits, and was given no
/// task) is already at it.
fn release(g: &Game<'_>, s: &State, handle: ScriptHandle, stays: bool) {
    let Some(ped) = g.ped_from_handle(handle).filter(|p| p.is_alive()) else { return };
    restore_group(s, &ped);
    if stays {
        return;
    }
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
            Stop::CalledOff(t().broken)
        }
    };
    gamepad::block(false);
    if play.phone_out {
        play.phone_out = false;
        gamepad::press(gamepad::PHONE_AWAY, PRESS_MS);
        zrox::log!("larp_chess: the player's character puts its phone away");
    }
    // The character is the player's again.
    if let Some(turn) = play.turn.take() {
        turn.cancel(g);
    }
    // Maia is not needed any more: it stops here.
    play.engine = None;
    notes::clear(g);
    match stop {
        Stop::CalledOff(why) => {
            zrox::log!("larp_chess: game called off: {why}");
            play.screen.hide(g);
            notes::say(g, why, notes::reading_ms(why));
            release(g, s, play.ped, play.seated);
            Phase::Cooldown { until: now + COOLDOWN_MS }
        }
        Stop::Scared(why) => {
            zrox::log!("larp_chess: game called off: {why}");
            play.screen.hide(g);
            notes::say(g, why, notes::reading_ms(why));
            if let (Some(ped), Ok(me)) = (g.ped_from_handle(play.ped).filter(|p| p.is_alive()), g.player()) {
                restore_group(s, &ped);
                let _ = ped.clear_tasks();
                if let Err(e) = ped.flee_from(&me.entity()) {
                    zrox::log!("larp_chess: the pedestrian couldn't be made to flee: {e:?}");
                }
            }
            Phase::Cooldown { until: now + COOLDOWN_MS }
        }
        Stop::Ended(ending) => {
            let (title, text, line) = (t().result)(ending);
            // How this pedestrian takes it is its own, and the same every time.
            let temper = roll(play.ped_address, 0x0BAD_105E);
            let (line, parting) = match ending {
                Ending::PlayerWon(_) if temper < FURIOUS_PERCENT && s.cfg.sore_losers => (t().furious, Some(Parting::Attack)),
                Ending::PlayerWon(_) if temper < SORE_PERCENT => (t().sulking, Some(Parting::WalkOff)),
                Ending::PlayerLost(_) if temper < GLOATING_PERCENT => (t().gloating, None),
                _ => (line, None),
            };
            play.parting = parting.map(|how| (now + PARTING_AFTER_MS, how));
            zrox::log!("larp_chess: game over: {ending:?} (the opponent's temper {temper}: {parting:?})");
            // The last position, without the cursor.
            let _ = play.screen.show(g, &s.assets, &play.m);
            let _ = g.big_message(title, text, 5.0);
            // What happened, then what the pedestrian has to say about it.
            let said = notes::spoken(g, s.cfg.subtitles, line, RESULT_MS, "");
            let both = if said.is_empty() { format!("{title}: {text}.") } else { format!("{title}: {text}. {said}") };
            notes::say(g, &both, RESULT_MS.max(notes::reading_ms(&both)));
            Phase::Finished { play, until: now + RESULT_MS }
        }
    }
}

/// One tick of a game. `Ok(Some(_))`: the game stops.
fn step(g: &Game<'_>, s: &State, play: &mut Play, now: u64, frame: &input::Frame) -> Result<Option<Stop>> {
    let me = g.player()?;
    let Some(ped) = g.ped_from_handle(play.ped).filter(|p| p.is_alive()) else {
        return Ok(Some(Stop::CalledOff(t().gone)));
    };
    if ped.death_state()?.is_dead() {
        return Ok(Some(Stop::CalledOff(t().dead)));
    }
    // Either player hurt: this is no time for chess.
    let (ped_health, my_health) = (ped.health()?, me.health()?);
    if ped_health < play.ped_health {
        return Ok(Some(Stop::CalledOff(t().opponent_hurt)));
    }
    if my_health < play.my_health {
        return Ok(Some(Stop::CalledOff(t().you_hurt)));
    }
    (play.ped_health, play.my_health) = (ped_health, my_health);
    // A weapon in the player's hand (the controller can't draw one during a game, the keyboard
    // can): nobody plays chess at gunpoint.
    if me.is_armed().unwrap_or(false) {
        return Ok(Some(Stop::Scared(t().weapon)));
    }
    if let Some(stop) = keep_opponent(g, play, &ped, &me, now)? {
        return Ok(Some(stop));
    }

    // The character stands still while the player plays: the controller is the board's.
    gamepad::block(true);
    if play.phone_at.is_some_and(|at| now >= at) && frame.hooked {
        play.phone_at = None;
        play.phone_out = true;
        gamepad::press(gamepad::PHONE_OUT, PRESS_MS);
        zrox::log!("larp_chess: the player's character takes its phone out");
    }
    if !frame.hooked && !play.warned_unblocked {
        play.warned_unblocked = true;
        notes::then(g, t().pad_free, notes::reading_ms(t().pad_free));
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

/// A place to stand by the player, on the side `from` is: ground a pedestrian can walk to, which
/// a seat it left, or a spot a walk back to never started for, may not be.
fn by_player(me: &Ped<'_>, from: Vec3) -> Option<Vec3> {
    let mine = me.position().ok()?;
    let level = Vec3::new(from.x, from.y, mine.z);
    let away = mine.distance(level);
    if away < 0.1 {
        return Some(Vec3::new(mine.x + STAND_BY_M, mine.y, mine.z));
    }
    let share = STAND_BY_M / away;
    Some(Vec3::new(mine.x + (from.x - mine.x) * share, mine.y + (from.y - mine.y) * share, mine.z))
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
    if play.seated {
        // Left alone as long as it sits. Once up (the game's own doing: it had enough of the
        // bench), it is an opponent like any other, kept where it now stands.
        if speed > FLEE_SPEED {
            return Ok(Some(Stop::CalledOff(t().fled)));
        }
        if off_spot > GOT_UP_M {
            zrox::log!("larp_chess: the sitting opponent got up ({off_spot:.1} m from its seat, {speed:.1} m/s)");
            play.seated = false;
            play.spot = at;
            play.spot_is_seat = true;
            let hold = ped.face(&me.entity(), None)?;
            play.hold = Some(hold);
            play.hold_at = now + HOLD_EVERY_MS;
            play.hold_status = hold.status(g);
        }
        return Ok(None);
    }
    let status = play.hold.map_or(TaskStatus::Done, |task| task.status(g));
    if status != play.hold_status {
        zrox::log!("larp_chess: opponent's task {:?} -> {status:?} ({off_spot:.1} m off its spot, {speed:.1} m/s, returning={})", play.hold_status, play.returning);
        play.hold_status = status;
    }

    if speed > FLEE_SPEED {
        return Ok(Some(Stop::CalledOff(t().fled)));
    }
    // Away means further than it is ever left standing: a step or two from its spot (it shuffles
    // while it turns to the player) is where it plays from, however long it stays there.
    if off_spot > DRIFT_M {
        let since = *play.away_since.get_or_insert(now);
        if off_spot > LEAVE_M || now.saturating_sub(since) > AWAY_MAX_MS {
            return Ok(Some(Stop::CalledOff(t().left)));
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
            play.hold = Some(ped.face(&me.entity(), None)?);
            play.hold_at = now + HOLD_EVERY_MS;
            zrox::log!("larp_chess: opponent back at its spot");
        } else if may_act && (!status.is_active() || (status == TaskStatus::Waiting && now >= play.calm_at + WALK_BACK_PATIENCE_MS)) {
            // The walk back ended short of the spot, was pushed aside, or was never started (the
            // pedestrian goes on walking away, the task left waiting): once more.
            // This time to the player's side, in case its spot is what can't be walked to.
            act(play, "still away");
            if let Some(place) = by_player(me, play.spot) {
                play.spot = place;
                play.spot_is_seat = false;
            }
            ped.clear_tasks()?;
            play.hold = Some(ped.go_to(play.spot, Gait::Walk)?);
        }
    } else if off_spot > DRIFT_M {
        if may_act {
            act(play, "is leaving");
            notes::say(g, t().restless, 2500);
            if play.spot_is_seat {
                if let Some(place) = by_player(me, play.spot) {
                    play.spot = place;
                    play.spot_is_seat = false;
                }
            }
            ped.clear_tasks()?;
            play.hold = Some(ped.go_to(play.spot, Gait::Walk)?);
            play.returning = true;
        }
    } else if status == TaskStatus::Paused {
        // Something took its attention: back to the board before it walks off.
        if may_act {
            act(play, "is distracted");
            ped.clear_tasks()?;
            play.hold = Some(ped.face(&me.entity(), None)?);
            play.hold_at = now + HOLD_EVERY_MS;
        }
    } else if !status.is_active() || now >= play.hold_at {
        // The task ran out (the game ends an endless one after a while), or just to be sure.
        play.hold = Some(ped.face(&me.entity(), None)?);
        play.hold_at = now + HOLD_EVERY_MS;
    }
    play.hold_status = play.hold.map_or(TaskStatus::Done, |task| task.status(g));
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
                // A lot behind and seeing nothing for it, turn after turn, it gives the game up.
                let behind = -ahead(play.m.position());
                let gives_up = play.nerve.is_some_and(|nerve| play.despair.look(play.m.position(), choice.outlook, nerve));
                if gives_up {
                    play.m.give_up();
                    zrox::log!("larp_chess: the opponent gives up ({behind} behind on the board, outlook {:?})", choice.outlook);
                } else {
                    play.m.supply(choice.m);
                }
                if s.cfg.debug {
                    let which = if choice.first { "the move people play most" } else { "not the move people play most" };
                    zrox::log!("larp_chess debug: Maia chose {which} ({}.{:02} %); {behind} behind on the board, outlook {:?}", choice.share / 100, choice.share % 100, choice.outlook);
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
    // Whose turn it is is only a remark: it doesn't cut short what the player is reading (how to
    // play, at the start of a game). A check or a question does.
    let say = |text: &str, ms: u64| notes::say(g, text, ms);
    let brief = |text: &str, ms: u64| notes::brief(g, text, ms);
    let t = t();
    match event {
        Event::PlayerMoved { check, .. } | Event::OpponentMoved { check, .. } => {
            let by_player = matches!(event, Event::PlayerMoved { .. });
            if let Some(m) = play.m.last_move() {
                let mut uci = [0u8; 5];
                let n = m.write_uci(&mut uci);
                zrox::log!("larp_chess: {} plays {}", if by_player { "player" } else { "opponent" }, core::str::from_utf8(&uci[..n]).unwrap_or("?"));
            }
            match (by_player, check) {
                (true, true) => say(t.check_given, 2500),
                (true, false) => brief(t.thinking, 2000),
                (false, true) => say(t.check_received, 3500),
                (false, false) => brief(t.your_move, 2000),
            }
        }
        Event::NotYourTurn => brief(t.thinking, 1500),
        Event::CannotDoThat => brief(t.cannot, 1500),
        Event::ResignAsked => say(t.resign_ask, 4000),
        Event::PromotionAsked => say(t.promotion_ask, notes::reading_ms(t.promotion_ask)),
        Event::Ended(ending) => return Some(ending),
        Event::Cursor | Event::PickedUp | Event::PutBack => {}
    }
    None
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
