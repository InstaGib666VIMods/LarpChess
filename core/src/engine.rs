//! The chess engine (Lc0 with a Maia network) as a program running beside the game, talked to
//! through its standard input and output.
//!
//! Nothing here waits: the engine is started, written to, and what it has said so far is read,
//! each in an instant, so all of it can be done from the game's own thread, tick after tick.
//! The engine dies with the [`Engine`] value, and with the game should the game go first.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::{null, null_mut};

use crate::chess::{Move, Position};
use crate::uci::{self, Care, Choice, Search};

/// Finds a function of the system by name (`CreateProcessW`…). The game's side and the tests
/// each have their own way to.
pub type Resolve = fn(&str) -> Option<*const c_void>;

/// An engine that has not said it is ready after this long (ms) is given up on.
pub const START_PATIENCE_MS: u64 = 20_000;
/// So is one that has not answered a position after this long.
pub const MOVE_PATIENCE_MS: u64 = 8000;
/// How many of the engine's own remarks are kept for the log.
const NOTES: usize = 12;

type Handle = *mut c_void;

#[repr(C)]
struct SecurityAttributes {
    length: u32,
    descriptor: *mut c_void,
    inherit: i32,
}

#[repr(C)]
struct StartupInfo {
    cb: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    x: u32,
    y: u32,
    x_size: u32,
    y_size: u32,
    x_chars: u32,
    y_chars: u32,
    fill: u32,
    flags: u32,
    show_window: u16,
    reserved2_len: u16,
    reserved2: *mut u8,
    stdin: Handle,
    stdout: Handle,
    stderr: Handle,
}

#[repr(C)]
struct StartupInfoEx {
    info: StartupInfo,
    attributes: *mut c_void,
}

#[repr(C)]
struct ProcessInformation {
    process: Handle,
    thread: Handle,
    process_id: u32,
    thread_id: u32,
}

const HANDLE_FLAG_INHERIT: u32 = 1;
const STARTF_USESTDHANDLES: u32 = 0x100;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
const PROC_THREAD_ATTRIBUTE_HANDLE_LIST: usize = 0x0002_0002;
const STILL_ACTIVE: u32 = 259;
const JOB_EXTENDED_LIMIT_INFORMATION: i32 = 9;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
const PIPE_BYTES: u32 = 65_536;

type CreateProcess = unsafe extern "system" fn(
    *const u16,
    *mut u16,
    *const c_void,
    *const c_void,
    i32,
    u32,
    *const c_void,
    *const u16,
    *const StartupInfoEx,
    *mut ProcessInformation,
) -> i32;

/// The system's functions this needs.
struct Api {
    create_pipe: unsafe extern "system" fn(*mut Handle, *mut Handle, *const SecurityAttributes, u32) -> i32,
    set_handle_information: unsafe extern "system" fn(Handle, u32, u32) -> i32,
    create_process: CreateProcess,
    peek_named_pipe: unsafe extern "system" fn(Handle, *mut u8, u32, *mut u32, *mut u32, *mut u32) -> i32,
    read_file: unsafe extern "system" fn(Handle, *mut u8, u32, *mut u32, *mut c_void) -> i32,
    write_file: unsafe extern "system" fn(Handle, *const u8, u32, *mut u32, *mut c_void) -> i32,
    close_handle: unsafe extern "system" fn(Handle) -> i32,
    terminate_process: unsafe extern "system" fn(Handle, u32) -> i32,
    get_exit_code_process: unsafe extern "system" fn(Handle, *mut u32) -> i32,
    get_last_error: unsafe extern "system" fn() -> u32,
    initialize_attributes: unsafe extern "system" fn(*mut c_void, u32, u32, *mut usize) -> i32,
    update_attribute: unsafe extern "system" fn(*mut c_void, u32, usize, *const c_void, usize, *mut c_void, *mut usize) -> i32,
    delete_attributes: unsafe extern "system" fn(*mut c_void),
    /// A job that takes the engine down with the game; done without where the system has none.
    job: Option<Job>,
}

#[derive(Clone, Copy)]
struct Job {
    create: unsafe extern "system" fn(*const c_void, *const u16) -> Handle,
    set_information: unsafe extern "system" fn(Handle, i32, *const c_void, u32) -> i32,
    assign: unsafe extern "system" fn(Handle, Handle) -> i32,
}

impl Api {
    fn find(resolve: Resolve) -> Result<Self, String> {
        macro_rules! need {
            ($name:literal) => {
                // SAFETY: the pointer is the system's function of that name, whose signature is
                // the field's.
                unsafe { core::mem::transmute::<*const c_void, _>(resolve($name).ok_or_else(|| format!("{} not found", $name))?) }
            };
        }
        let job = match (resolve("CreateJobObjectW"), resolve("SetInformationJobObject"), resolve("AssignProcessToJobObject")) {
            // SAFETY: as above.
            (Some(create), Some(set), Some(assign)) => unsafe {
                Some(Job { create: core::mem::transmute(create), set_information: core::mem::transmute(set), assign: core::mem::transmute(assign) })
            },
            _ => None,
        };
        Ok(Self {
            create_pipe: need!("CreatePipe"),
            set_handle_information: need!("SetHandleInformation"),
            create_process: need!("CreateProcessW"),
            peek_named_pipe: need!("PeekNamedPipe"),
            read_file: need!("ReadFile"),
            write_file: need!("WriteFile"),
            close_handle: need!("CloseHandle"),
            terminate_process: need!("TerminateProcess"),
            get_exit_code_process: need!("GetExitCodeProcess"),
            get_last_error: need!("GetLastError"),
            initialize_attributes: need!("InitializeProcThreadAttributeList"),
            update_attribute: need!("UpdateProcThreadAttribute"),
            delete_attributes: need!("DeleteProcThreadAttributeList"),
            job,
        })
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(core::iter::once(0)).collect()
}

/// A program started with its input and output held here.
struct Process {
    api: Api,
    process: Handle,
    /// What is written here the program reads, and what it writes is read there.
    to_it: Handle,
    from_it: Handle,
    job: Handle,
    /// What it wrote that doesn't end a line yet.
    partial: Vec<u8>,
}

impl Process {
    /// Starts `command_line` (the program's path in quotes, then its arguments) in `folder`,
    /// without a window, with nothing of the game's but the two pipes.
    fn start(resolve: Resolve, command_line: &str, folder: &str) -> Result<Self, String> {
        let api = Api::find(resolve)?;
        let inheritable = SecurityAttributes { length: core::mem::size_of::<SecurityAttributes>() as u32, descriptor: null_mut(), inherit: 1 };
        let (mut its_in, mut to_it, mut from_it, mut its_out) = (null_mut(), null_mut(), null_mut(), null_mut());
        // SAFETY: plain system calls on handles made right here; each is closed once, by the
        // lines below or by `Drop`.
        unsafe {
            let fail = |api: &Api, what: &str| format!("{what} failed (error {})", (api.get_last_error)());
            if (api.create_pipe)(&mut its_in, &mut to_it, &inheritable, PIPE_BYTES) == 0 {
                return Err(fail(&api, "CreatePipe"));
            }
            if (api.create_pipe)(&mut from_it, &mut its_out, &inheritable, PIPE_BYTES) == 0 {
                let error = fail(&api, "CreatePipe");
                (api.close_handle)(its_in);
                (api.close_handle)(to_it);
                return Err(error);
            }
            // This side's ends are not for the program: it would otherwise keep its own input
            // open and never see it close.
            (api.set_handle_information)(to_it, HANDLE_FLAG_INHERIT, 0);
            (api.set_handle_information)(from_it, HANDLE_FLAG_INHERIT, 0);

            // The program gets its two ends and none of the game's other handles.
            let its_handles = [its_in, its_out];
            let mut size = 0usize;
            (api.initialize_attributes)(null_mut(), 1, 0, &mut size);
            let mut attributes = alloc::vec![0u64; size / 8 + 1];
            let list = attributes.as_mut_ptr() as *mut c_void;
            let listed = (api.initialize_attributes)(list, 1, 0, &mut size) != 0;
            let mut started = false;
            let mut error = String::new();
            let mut made = ProcessInformation { process: null_mut(), thread: null_mut(), process_id: 0, thread_id: 0 };
            if !listed {
                error = fail(&api, "InitializeProcThreadAttributeList");
            } else {
                if (api.update_attribute)(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                    its_handles.as_ptr() as *const c_void,
                    core::mem::size_of_val(&its_handles),
                    null_mut(),
                    null_mut(),
                ) == 0
                {
                    error = fail(&api, "UpdateProcThreadAttribute");
                } else {
                    let startup = StartupInfoEx {
                        info: StartupInfo {
                            cb: core::mem::size_of::<StartupInfoEx>() as u32,
                            reserved: null_mut(),
                            desktop: null_mut(),
                            title: null_mut(),
                            x: 0,
                            y: 0,
                            x_size: 0,
                            y_size: 0,
                            x_chars: 0,
                            y_chars: 0,
                            fill: 0,
                            flags: STARTF_USESTDHANDLES,
                            show_window: 0,
                            reserved2_len: 0,
                            reserved2: null_mut(),
                            stdin: its_in,
                            stdout: its_out,
                            stderr: its_out,
                        },
                        attributes: list,
                    };
                    let mut command_line = wide(command_line);
                    let folder = wide(folder);
                    started = (api.create_process)(
                        null(),
                        command_line.as_mut_ptr(),
                        null(),
                        null(),
                        1,
                        CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT | BELOW_NORMAL_PRIORITY_CLASS,
                        null(),
                        folder.as_ptr(),
                        &startup,
                        &mut made,
                    ) != 0;
                    if !started {
                        error = fail(&api, "CreateProcessW");
                    }
                }
                (api.delete_attributes)(list);
            }
            // The program's ends are the program's now (or nobody's).
            (api.close_handle)(its_in);
            (api.close_handle)(its_out);
            if !started {
                (api.close_handle)(to_it);
                (api.close_handle)(from_it);
                return Err(error);
            }
            (api.close_handle)(made.thread);

            let mut job = null_mut();
            if let Some(j) = api.job {
                job = (j.create)(null(), null());
                if !job.is_null() {
                    // JOBOBJECT_EXTENDED_LIMIT_INFORMATION, of which only the flags matter
                    // (a u32, 16 bytes in).
                    let mut limits = [0u64; 18];
                    limits[2] = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE as u64;
                    (j.set_information)(job, JOB_EXTENDED_LIMIT_INFORMATION, limits.as_ptr() as *const c_void, core::mem::size_of_val(&limits) as u32);
                    (j.assign)(job, made.process);
                }
            }
            Ok(Self { api, process: made.process, to_it, from_it, job, partial: Vec::new() })
        }
    }

    /// `None` while it runs, its exit code once it has stopped.
    fn exited(&self) -> Option<u32> {
        let mut code = 0u32;
        // SAFETY: the handle is this process's until `Drop`.
        let known = unsafe { (self.api.get_exit_code_process)(self.process, &mut code) } != 0;
        (known && code != STILL_ACTIVE).then_some(code)
    }

    fn write(&mut self, text: &str) -> bool {
        let mut rest = text.as_bytes();
        while !rest.is_empty() {
            let mut written = 0u32;
            // SAFETY: `rest` is readable for its length; the handle is this pipe's until `Drop`.
            let ok = unsafe { (self.api.write_file)(self.to_it, rest.as_ptr(), rest.len() as u32, &mut written, null_mut()) } != 0;
            if !ok || written == 0 {
                return false;
            }
            rest = &rest[written as usize..];
        }
        true
    }

    /// The lines the program has written since the last call, without waiting for more.
    fn lines(&mut self, mut each: impl FnMut(&str)) {
        loop {
            let mut waiting = 0u32;
            // SAFETY: the handle is this pipe's until `Drop`; nothing is copied out.
            let ok = unsafe { (self.api.peek_named_pipe)(self.from_it, null_mut(), 0, null_mut(), &mut waiting, null_mut()) } != 0;
            if !ok || waiting == 0 {
                break;
            }
            let mut chunk = [0u8; 4096];
            let mut read = 0u32;
            // SAFETY: `chunk` is writable for the length given; that many bytes are waiting, so
            // this returns at once.
            let ok = unsafe { (self.api.read_file)(self.from_it, chunk.as_mut_ptr(), waiting.min(chunk.len() as u32), &mut read, null_mut()) } != 0;
            if !ok || read == 0 {
                break;
            }
            self.partial.extend_from_slice(&chunk[..read as usize]);
        }
        while let Some(end) = self.partial.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.partial.drain(..=end).collect();
            each(String::from_utf8_lossy(&line).trim_end());
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: each handle is this value's, and closed here once.
        unsafe {
            (self.api.terminate_process)(self.process, 0);
            (self.api.close_handle)(self.to_it);
            (self.api.close_handle)(self.from_it);
            if !self.job.is_null() {
                (self.api.close_handle)(self.job);
            }
            (self.api.close_handle)(self.process);
        }
    }
}

/// The engine, asked for the opponent's moves one position at a time.
pub struct Engine {
    process: Process,
    started: u64,
    ready: bool,
    /// The position it was last asked about (by how many moves led to it) and when.
    asked: Option<(usize, u64)>,
    /// What it has said about that position, and whether it has finished.
    search: Search,
    answered: bool,
    /// What it said that is not part of the exchange: mostly what went wrong.
    notes: Vec<String>,
    /// What it said went wrong (`error …`), after which nothing more is expected of it.
    failed: Option<String>,
    /// How carefully its moves are chosen from what it says ([`uci::Care`]).
    care: Care,
}

impl Engine {
    /// Starts `program` (Lc0) with the network `weights`, both full paths, in `folder`.
    pub fn start(resolve: Resolve, program: &str, weights: &str, folder: &str, now: u64) -> Result<Self, String> {
        let command_line = format!("\"{program}\" \"--weights={weights}\" --threads=1");
        let mut process = Process::start(resolve, &command_line, folder)?;
        // One look at each position, and what it thinks of every move.
        if !process.write("uci\nsetoption name VerboseMoveStats value true\nisready\n") {
            return Err(String::from("the engine doesn't listen"));
        }
        Ok(Self { process, started: now, ready: false, asked: None, search: Search::new(), answered: false, notes: Vec::new(), failed: None, care: Care::FULL })
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    /// The engine's own remarks since the last call.
    pub fn notes(&mut self) -> Vec<String> {
        core::mem::take(&mut self.notes)
    }

    /// Hears what the engine has said. `Err`: it is of no use any more.
    pub fn listen(&mut self, now: u64) -> Result<(), String> {
        let (ready, searching) = (&mut self.ready, self.asked.is_some() && !self.answered);
        let (search, answered, notes, failed) = (&mut self.search, &mut self.answered, &mut self.notes, &mut self.failed);
        self.process.lines(|line| {
            if line == "readyok" {
                *ready = true;
            } else if line.starts_with("bestmove") || line.starts_with("info ") {
                if searching && !*answered {
                    *answered = search.line(line);
                }
            } else if !(line.is_empty() || line.starts_with("option ") || line.starts_with("id ") || line == "uciok") {
                if notes.len() == NOTES {
                    notes.remove(0);
                }
                notes.push(String::from(line));
                if line.starts_with("error") && failed.is_none() {
                    *failed = Some(String::from(line));
                }
            }
        });
        if let Some(said) = &self.failed {
            return Err(format!("the engine says: {said}"));
        }
        if let Some(code) = self.process.exited() {
            return Err(format!("the engine stopped (code {code}): {}", self.notes.last().map_or("it said nothing", |s| s.as_str())));
        }
        if !self.ready && now.saturating_sub(self.started) > START_PATIENCE_MS {
            return Err(String::from("the engine never got ready"));
        }
        Ok(())
    }

    /// How carefully the moves are chosen from now on: less than fully makes an opponent weaker
    /// than the people the network learnt from.
    pub fn set_care(&mut self, care: Care) {
        self.care = care;
    }

    /// The opponent's move in `position`, reached from the start by `moves`. `Ok(None)`: not
    /// yet, ask again on the next tick. `roll` draws among the likely moves ([`uci`]).
    pub fn choose(&mut self, moves: &[Move], position: &Position, now: u64, roll: u64) -> Result<Option<Choice>, String> {
        self.listen(now)?;
        if !self.ready {
            return Ok(None);
        }
        match self.asked {
            Some((count, _)) if count == moves.len() && self.answered => {
                self.search.choose(position, roll, self.care).map(Some).ok_or_else(|| String::from("the engine named no legal move"))
            }
            Some((_, at)) if !self.answered => {
                // Still on the position it was asked about (this one, or one that no longer
                // matters and that it must finish first).
                if now.saturating_sub(at) > MOVE_PATIENCE_MS {
                    return Err(String::from("the engine doesn't answer"));
                }
                Ok(None)
            }
            _ => {
                let mut command = String::new();
                uci::position_command(moves, &mut command);
                command.push_str("go nodes 1\n");
                if !self.process.write(&command) {
                    return Err(String::from("the engine doesn't listen"));
                }
                self.asked = Some((moves.len(), now));
                self.search = Search::new();
                self.answered = false;
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    extern "system" {
        fn GetModuleHandleA(name: *const u8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
    }

    fn resolve(name: &str) -> Option<*const c_void> {
        let name = format!("{name}\0");
        [b"kernelbase.dll\0".as_slice(), b"kernel32.dll\0".as_slice()].into_iter().find_map(|module| {
            // SAFETY: both names end with a zero; these two modules are in every process.
            let found = unsafe { GetProcAddress(GetModuleHandleA(module.as_ptr()), name.as_ptr()) };
            (!found.is_null()).then_some(found)
        })
    }

    /// Where the engine was put (`maia` beside `core`); `None` where it wasn't downloaded.
    fn folder() -> Option<PathBuf> {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent()?.join("maia");
        folder.join("lc0.exe").exists().then_some(folder)
    }

    fn start(folder: &PathBuf, weights: &str, clock: Instant) -> Result<Engine, String> {
        let path = |name: &str| folder.join(name).to_string_lossy().replace('/', "\\");
        Engine::start(resolve, &path("lc0.exe"), &path(weights), &path(""), clock.elapsed().as_millis() as u64)
    }

    /// Asks tick after tick, as the game does, until the engine has chosen.
    fn wait(engine: &mut Engine, moves: &[Move], position: &Position, clock: Instant, roll: u64) -> Result<Choice, String> {
        loop {
            if let Some(choice) = engine.choose(moves, position, clock.elapsed().as_millis() as u64, roll)? {
                return Ok(choice);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn maia_plays_a_whole_game_against_itself() {
        let Some(folder) = folder() else {
            eprintln!("no engine in ../maia: not tested");
            return;
        };
        let clock = Instant::now();
        let mut engine = start(&folder, "maia-1500.pb.gz", clock).expect("the engine starts");
        let mut position = Position::start();
        let mut moves = Vec::new();
        let mut roll = 0x1234_5678_9ABC_DEF1u64;
        let mut firsts = 0;
        while position.outcome().is_none() && moves.len() < 120 {
            roll = roll.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let choice = wait(&mut engine, &moves, &position, clock, roll >> 20).expect("the engine answers");
            assert!(position.legal_moves().as_slice().contains(&choice.m));
            // Asked again about the same position, it doesn't think twice.
            assert!(engine.choose(&moves, &position, clock.elapsed().as_millis() as u64, roll).unwrap().is_some());
            firsts += choice.first as usize;
            position = position.play(choice.m);
            moves.push(choice.m);
        }
        let mut game = String::new();
        uci::position_command(&moves, &mut game);
        eprintln!("{} moves in {} ms, {firsts} of them the likeliest: {game}", moves.len(), clock.elapsed().as_millis());
        assert!(moves.len() >= 30, "the game was over after {} moves", moves.len());
        // Mostly the likeliest move, but not always: two games are not the same.
        assert!(firsts * 3 > moves.len() * 2 && firsts < moves.len(), "{firsts} of {}", moves.len());
        assert!(engine.notes().iter().any(|note| note.contains("maia-1500")));
    }

    /// One game between two ways of choosing from the same network, `white` and `black`. The
    /// result for white: 2 a win, 1 a draw, 0 a loss. A game that goes on for ever is given to the
    /// side with clearly more on the board.
    fn game(engine: &mut Engine, white: Care, black: Care, clock: Instant, seed: &mut u64) -> u32 {
        use crate::chess::{is_white, kind, Outcome, EMPTY};
        let mut position = Position::start();
        let mut moves = Vec::new();
        let mut seen = vec![position.key()];
        loop {
            match position.outcome() {
                Some(Outcome::Checkmate) => return if position.white_to_move { 0 } else { 2 },
                Some(_) => return 1,
                None => {}
            }
            let key = position.key();
            if seen.iter().filter(|&&k| k == key).count() >= 3 {
                return 1;
            }
            if moves.len() >= 300 {
                let worth = [0i32, 1, 3, 3, 5, 9, 0];
                let balance: i32 = position.board.iter().filter(|&&p| p != EMPTY).map(|&p| worth[kind(p) as usize] * if is_white(p) { 1 } else { -1 }).sum();
                return if balance >= 3 { 2 } else if balance <= -3 { 0 } else { 1 };
            }
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            engine.set_care(if position.white_to_move { white } else { black });
            let choice = loop {
                if let Some(choice) = engine.choose(&moves, &position, clock.elapsed().as_millis() as u64, *seed >> 16).expect("the engine answers") {
                    break choice;
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            position = position.play(choice.m);
            moves.push(choice.m);
            seen.push(position.key());
        }
    }

    /// Not a check but a measurement, run by hand (`cargo test --release giving_up -- --ignored
    /// --nocapture`): had a side given up when it was so far behind on the board, with the game
    /// seen as so bad, for so many turns in a row, how did the games it would have given up end?
    /// `LARPCHESS_GAMES` games (default 100) of the network `LARPCHESS_NETWORK` (default 1100)
    /// against itself playing carelessly.
    #[test]
    #[ignore]
    fn how_the_games_end_that_giving_up_would_have_cut_short() {
        use crate::chess::Outcome;
        use crate::nerve::{ahead, Despair, Nerve};
        let Some(folder) = folder() else { return };
        let games: u32 = std::env::var("LARPCHESS_GAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
        let network = std::env::var("LARPCHESS_NETWORK").unwrap_or_else(|_| String::from("1100"));
        let mut nerves = Vec::new();
        for behind in [3, 5, 7, 9] {
            for outlook in [-700, -800, -900, -950] {
                for turns in [1u8, 2, 3, 4] {
                    nerves.push(Nerve { behind, outlook, turns });
                }
            }
        }
        // For each nerve: games given up, of which lost anyway, drawn, won; moves spared.
        let mut tally = vec![[0u32; 5]; nerves.len()];
        let clock = Instant::now();
        let mut engine = start(&folder, &format!("maia-{network}.pb.gz"), clock).expect("the engine starts");
        let mut seed = 0x0123_4567_89AB_CDEFu64;
        let mut plies_played = 0u32;
        for n in 0..games {
            let careless = Care::less(300 + 100 * (n % 6), 40 * (n % 4));
            let (white, black) = if n % 2 == 0 { (careless, Care::FULL) } else { (Care::FULL, careless) };
            let mut position = Position::start();
            let mut moves: Vec<Move> = Vec::new();
            let mut seen = vec![position.key()];
            // For each nerve and side: its count, and the ply it gave up at.
            let mut despair = vec![[Despair::new(); 2]; nerves.len()];
            let mut gave_up: Vec<Option<(usize, usize)>> = vec![None; nerves.len()];
            // The result for white: 2 a win, 1 a draw, 0 a loss.
            let result = loop {
                match position.outcome() {
                    Some(Outcome::Checkmate) => break if position.white_to_move { 0 } else { 2 },
                    Some(_) => break 1,
                    None => {}
                }
                let key = position.key();
                if seen.iter().filter(|&&k| k == key).count() >= 3 {
                    break 1;
                }
                if moves.len() >= 300 {
                    let balance = ahead(&position) * if position.white_to_move { 1 } else { -1 };
                    break if balance >= 3 { 2 } else if balance <= -3 { 0 } else { 1 };
                }
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                engine.set_care(if position.white_to_move { white } else { black });
                let choice = loop {
                    if let Some(choice) = engine.choose(&moves, &position, clock.elapsed().as_millis() as u64, seed >> 16).expect("the engine answers") {
                        break choice;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                };
                let side = position.white_to_move as usize;
                for (i, nerve) in nerves.iter().enumerate() {
                    if gave_up[i].is_none() && despair[i][side].look(&position, choice.outlook, *nerve) {
                        gave_up[i] = Some((side, moves.len()));
                    }
                }
                position = position.play(choice.m);
                moves.push(choice.m);
                seen.push(position.key());
            };
            plies_played += moves.len() as u32;
            for (i, given) in gave_up.iter().enumerate() {
                if let Some((side, ply)) = *given {
                    let for_it = if side == 1 { result } else { 2 - result };
                    tally[i][0] += 1;
                    tally[i][1 + [0usize, 1, 2][for_it as usize]] += 1;
                    tally[i][4] += (moves.len() - ply) as u32 / 2;
                }
            }
        }
        eprintln!("maia-{network}: {games} games, {} moves each on average", plies_played / games.max(1) / 2);
        eprintln!("behind outlook turns | given up | lost anyway  drawn  won | moves spared each");
        for (nerve, t) in nerves.iter().zip(&tally) {
            eprintln!("{:>6} {:>7} {:>5} | {:>8} | {:>11} {:>6} {:>4} | {:>5}", nerve.behind, nerve.outlook, nerve.turns, t[0], t[1], t[2], t[3], t[4] / t[0].max(1));
        }
    }

    /// Not a check but a measurement, run by hand (`cargo test --release -- --ignored
    /// --nocapture`): how much weaker than the network played with all its care each careless way
    /// of playing it is, from games between the two. `LARPCHESS_GAMES` games each (default 100),
    /// for the `lapses:slips` pairs in `LARPCHESS_CARE` (default a spread of them).
    #[test]
    #[ignore]
    fn how_much_weaker_carelessness_makes_the_weakest_network() {
        let Some(folder) = folder() else { return };
        let games: u32 = std::env::var("LARPCHESS_GAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
        let pair = |text: &str| {
            let (lapses, slips) = text.trim().split_once(':')?;
            Some((lapses.parse::<u32>().ok()?, slips.parse::<u32>().ok()?))
        };
        let cares: Vec<(u32, u32)> = std::env::var("LARPCHESS_CARE")
            .map(|v| v.split(',').filter_map(pair).collect())
            .unwrap_or_else(|_| vec![(150, 0), (300, 0), (450, 0), (600, 0), (800, 0), (1000, 0), (970, 30), (940, 60), (900, 100)]);
        let results: Vec<((u32, u32), u32)> = std::thread::scope(|scope| {
            let runs: Vec<_> = cares
                .iter()
                .map(|&(lapses, slips)| {
                    let folder = &folder;
                    scope.spawn(move || {
                        let clock = Instant::now();
                        let mut engine = start(folder, "maia-1100.pb.gz", clock).expect("the engine starts");
                        let less = Care::less(lapses, slips);
                        let mut seed = 0x9E37_79B9_7F4A_7C15u64 ^ (lapses as u64 * 7919 + slips as u64 * 104_729);
                        let mut points = 0;
                        for n in 0..games {
                            // The careless side plays white every other game.
                            points += if n % 2 == 0 {
                                game(&mut engine, less, Care::FULL, clock, &mut seed)
                            } else {
                                2 - game(&mut engine, Care::FULL, less, clock, &mut seed)
                            };
                        }
                        ((lapses, slips), points)
                    })
                })
                .collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        for ((lapses, slips), points) in results {
            let score = (points as f64 / (2 * games) as f64).clamp(0.005, 0.995);
            let gap = -400.0 * (1.0 / score - 1.0).log10();
            eprintln!("lapses {lapses:>4}, slips {slips:>3}: {:.1} % of the points over {games} games, about {gap:+.0} Elo", score * 100.0);
        }
    }

    /// As the mod finds them inside the game (`mod/src/maia.rs`).
    fn resolve_as_in_the_game(name: &str) -> Option<*const c_void> {
        use zrox_rt::win32::resolve_proc;
        // SAFETY: both modules are in every Windows process.
        unsafe { resolve_proc("kernelbase.dll", name).or_else(|| resolve_proc("kernel32.dll", name)) }
    }

    #[test]
    fn the_game_s_way_to_find_the_system_s_functions_starts_the_engine_too() {
        for name in ["CreateJobObjectW", "SetInformationJobObject", "AssignProcessToJobObject", "GetModuleFileNameW", "GetFileAttributesW"] {
            assert!(resolve_as_in_the_game(name).is_some(), "{name} not found");
        }
        assert!(Api::find(resolve_as_in_the_game).is_ok_and(|api| api.job.is_some()));
        let Some(folder) = folder() else { return };
        let clock = Instant::now();
        let path = |name: &str| folder.join(name).to_string_lossy().replace('/', "\\");
        let mut engine = Engine::start(resolve_as_in_the_game, &path("lc0.exe"), &path("maia-1100.pb.gz"), &path(""), 0).expect("the engine starts");
        let choice = wait(&mut engine, &[], &Position::start(), clock, 7).expect("the engine answers");
        assert!(Position::start().legal_moves().as_slice().contains(&choice.m));
    }

    #[test]
    fn an_engine_that_is_not_there_is_an_error_not_a_wait() {
        let Some(folder) = folder() else { return };
        let clock = Instant::now();
        assert!(start(&folder.join("nowhere"), "maia-1500.pb.gz", clock).is_err());
        // A network that is not there: the engine starts, then stops when asked to play.
        let mut engine = start(&folder, "maia-0000.pb.gz", clock).expect("the engine starts");
        let error = wait(&mut engine, &[], &Position::start(), clock, 0).expect_err("no network, no move");
        eprintln!("without its network: {error}");
        assert!(error.contains("Cannot read weights"));
        assert!(clock.elapsed() < Duration::from_secs(5));
    }
}
