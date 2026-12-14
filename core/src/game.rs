//! One game between the player and an opponent, as the player drives it: a cursor on the board,
//! a piece picked up and put down, two clocks, and an opponent who takes a moment to answer.
//!
//! It knows nothing of the screen or the controller: buttons come in ([`Match::press`]), time
//! passes ([`Match::tick`]), and what happened comes out ([`Event`]).

use alloc::vec::Vec;

use crate::ai;
use crate::chess::{file_of, is_white, kind, rank_of, Move, Outcome, Position, BISHOP, EMPTY, KING, KNIGHT, QUEEN, ROOK};

/// What the player can press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    /// Picks up the piece under the cursor, or puts the picked-up piece down there.
    Confirm,
    /// Puts the picked-up piece back.
    Cancel,
    /// Asks to resign; a second press within [`RESIGN_CONFIRM_MS`] does it.
    Resign,
}

/// What a pawn reaching the last rank can become, in the order the player is offered them.
pub const PROMOTIONS: [u8; 4] = [QUEEN, KNIGHT, ROOK, BISHOP];

/// The player's pawn is about to reach the last rank, and the player is choosing what it becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Promoting {
    pub from: u8,
    pub to: u8,
    /// Which of [`PROMOTIONS`] is chosen for now.
    pub choice: usize,
}

impl Promoting {
    /// The piece kind chosen for now.
    pub fn piece(self) -> u8 {
        PROMOTIONS[self.choice % PROMOTIONS.len()]
    }

    /// The square the `n`th choice is shown on: the pawn's last square, then the squares behind
    /// it on its file.
    pub fn square(self, n: usize) -> u8 {
        let n = n.min(PROMOTIONS.len() - 1) as u8;
        if self.to >= 56 {
            self.to - 8 * n
        } else {
            self.to + 8 * n
        }
    }
}

/// A second press of [`Button::Resign`] within this time resigns.
pub const RESIGN_CONFIRM_MS: u64 = 4000;
/// With an engine playing the opponent ([`Match::set_engine`]): how long after the opponent's
/// thinking time its move is waited for before the built-in opponent plays instead.
pub const ENGINE_PATIENCE_MS: u64 = 5000;
/// Time that passed between two ticks counts for at most this much: a pause or a loading screen
/// doesn't run the clocks down.
const MAX_STEP_MS: u64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Checkmate,
    Time,
    Resignation,
    Stalemate,
    Repetition,
    FiftyMoves,
    InsufficientMaterial,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    PlayerWon(Reason),
    PlayerLost(Reason),
    Draw(Reason),
}

/// Something the player should hear about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The cursor moved.
    Cursor,
    /// A piece was picked up.
    PickedUp,
    /// The picked-up piece was put back.
    PutBack,
    /// The player moved; `check`: the opponent's king is now in check.
    PlayerMoved { capture: bool, check: bool },
    /// The opponent moved; `check`: the player's king is now in check.
    OpponentMoved { capture: bool, check: bool },
    /// Confirm was pressed where it does nothing: an empty square, the opponent's piece, a piece
    /// with no move, or a square the picked-up piece can't go to.
    CannotDoThat,
    /// Confirm was pressed while the opponent thinks.
    NotYourTurn,
    /// The player's pawn reaches the last rank: the player chooses what it becomes
    /// ([`Match::promoting`]).
    PromotionAsked,
    /// Resign was pressed once: again to confirm.
    ResignAsked,
    Ended(Ending),
}

pub struct Match {
    position: Position,
    player_white: bool,
    cursor: u8,
    selected: Option<u8>,
    promoting: Option<Promoting>,
    last_move: Option<Move>,
    /// What is left on the clocks (ms): the player's, then the opponent's.
    clocks: [u64; 2],
    increment_ms: u64,
    /// The opponent's care, 0 to 10 ([`ai::choose`]).
    level: u8,
    random: u64,
    /// The key of every position reached, to notice a third repetition.
    history: Vec<u64>,
    /// Every move played, in order.
    moves: Vec<Move>,
    /// The opponent's moves come from outside ([`Match::supply`]), and the one waiting to be played.
    engine: bool,
    supplied: Option<Move>,
    /// The opponent gives the game up instead of playing its next move ([`Match::give_up`]).
    giving_up: bool,
    /// When the opponent, whose turn it is, will move.
    reply_at: Option<u64>,
    last_tick: Option<u64>,
    resign_until: u64,
    ending: Option<Ending>,
}

impl Match {
    /// A new game. Each side starts with `base_ms` on its clock and gains `increment_ms` a move.
    pub fn new(player_white: bool, level: u8, seed: u64, base_ms: u64, increment_ms: u64) -> Self {
        let position = Position::start();
        Self {
            position,
            player_white,
            // The king's pawn: where most games start.
            cursor: if player_white { 12 } else { 52 },
            selected: None,
            promoting: None,
            last_move: None,
            clocks: [base_ms, base_ms],
            increment_ms,
            level,
            random: seed | 1,
            history: alloc::vec![position.key()],
            moves: Vec::new(),
            engine: false,
            supplied: None,
            giving_up: false,
            reply_at: None,
            last_tick: None,
            resign_until: 0,
            ending: None,
        }
    }

    pub fn position(&self) -> &Position {
        &self.position
    }

    pub fn player_white(&self) -> bool {
        self.player_white
    }

    pub fn cursor(&self) -> u8 {
        self.cursor
    }

    pub fn selected(&self) -> Option<u8> {
        self.selected
    }

    /// The choice the player is making for a pawn reaching the last rank, if one is being made.
    /// Meanwhile the directions change the choice, Confirm plays it and Cancel takes it back.
    pub fn promoting(&self) -> Option<Promoting> {
        self.promoting
    }

    pub fn last_move(&self) -> Option<Move> {
        self.last_move
    }

    pub fn ending(&self) -> Option<Ending> {
        self.ending
    }

    pub fn level(&self) -> u8 {
        self.level
    }

    /// Every move played so far, in order.
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// Whether the opponent's moves come from an engine ([`Match::supply`]) rather than from the
    /// built-in opponent. Turned off, the built-in opponent takes over, in the middle of a game too.
    pub fn set_engine(&mut self, on: bool) {
        self.engine = on;
        if !on {
            self.supplied = None;
            self.giving_up = false;
        }
    }

    pub fn engine(&self) -> bool {
        self.engine
    }

    /// The opponent is to move and an engine's move is wanted for it.
    pub fn awaiting(&self) -> bool {
        self.engine && self.ending.is_none() && !self.players_turn() && self.supplied.is_none() && !self.giving_up
    }

    /// The engine's move for the opponent; it is played when the opponent has thought long
    /// enough. `false`: not wanted, or not a legal move.
    pub fn supply(&mut self, m: Move) -> bool {
        if !self.awaiting() || !self.position.legal_moves().as_slice().contains(&m) {
            return false;
        }
        self.supplied = Some(m);
        true
    }

    /// The opponent gives the game up: when it has thought long enough, instead of a move.
    /// `false`: no move of its was wanted.
    pub fn give_up(&mut self) -> bool {
        if !self.awaiting() {
            return false;
        }
        self.giving_up = true;
        true
    }

    pub fn players_turn(&self) -> bool {
        self.ending.is_none() && self.position.white_to_move == self.player_white
    }

    /// The moves the picked-up piece has.
    pub fn targets(&self) -> Vec<Move> {
        let Some(from) = self.selected else { return Vec::new() };
        self.position.legal_moves().as_slice().iter().copied().filter(|m| m.from == from && (m.promotion == 0 || m.promotion == QUEEN)).collect()
    }

    /// The square of the king in check, if the side to move is in check.
    pub fn checked_king(&self) -> Option<u8> {
        if !self.position.in_check() {
            return None;
        }
        let white = self.position.white_to_move;
        self.position.board.iter().position(|&p| kind(p) == KING && is_white(p) == white).map(|i| i as u8)
    }

    /// What is left on a clock, in whole seconds rounded up: the player's (`true`) or the
    /// opponent's.
    pub fn seconds_left(&self, player: bool) -> u64 {
        (self.clocks[if player { 0 } else { 1 }] + 999) / 1000
    }

    /// A clock as `MM:SS` (at most `99:59`).
    pub fn clock_text(&self, player: bool) -> [u8; 5] {
        let s = self.seconds_left(player).min(99 * 60 + 59);
        let (m, s) = (s / 60, s % 60);
        [b'0' + (m / 10) as u8, b'0' + (m % 10) as u8, b':', b'0' + (s / 10) as u8, b'0' + (s % 10) as u8]
    }

    fn next_random(&mut self) -> u64 {
        self.random ^= self.random >> 12;
        self.random ^= self.random << 25;
        self.random ^= self.random >> 27;
        self.random.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A button press at time `now` (ms). `None`: nothing worth telling.
    pub fn press(&mut self, button: Button, now: u64) -> Option<Event> {
        if self.ending.is_some() {
            return None;
        }
        if let Some(mut promoting) = self.promoting {
            match button {
                // The choices are one under the other; left and right go through them too.
                Button::Up | Button::Left => promoting.choice = (promoting.choice + PROMOTIONS.len() - 1) % PROMOTIONS.len(),
                Button::Down | Button::Right => promoting.choice = (promoting.choice + 1) % PROMOTIONS.len(),
                Button::Cancel => {
                    // Back to the picked-up pawn.
                    self.promoting = None;
                    return Some(Event::Cursor);
                }
                Button::Confirm => {
                    self.promoting = None;
                    let m = Move { from: promoting.from, to: promoting.to, promotion: promoting.piece() };
                    return Some(self.move_for_player(m));
                }
                Button::Resign => return Some(self.resign(now)),
            }
            self.promoting = Some(promoting);
            return Some(Event::Cursor);
        }
        match button {
            Button::Up | Button::Down | Button::Left | Button::Right => {
                // Seen from the player's side: with black, "up" is towards the first rank.
                let (mut df, mut dr) = match button {
                    Button::Up => (0, 1),
                    Button::Down => (0, -1),
                    Button::Left => (-1, 0),
                    _ => (1, 0),
                };
                if !self.player_white {
                    df = -df;
                    dr = -dr;
                }
                let (file, rank) = (file_of(self.cursor) + df, rank_of(self.cursor) + dr);
                if !(0..8).contains(&file) || !(0..8).contains(&rank) {
                    return None;
                }
                self.cursor = (rank * 8 + file) as u8;
                Some(Event::Cursor)
            }
            Button::Cancel => self.selected.take().map(|_| Event::PutBack),
            Button::Resign => Some(self.resign(now)),
            Button::Confirm => Some(self.confirm()),
        }
    }

    fn resign(&mut self, now: u64) -> Event {
        if now < self.resign_until {
            self.end(Ending::PlayerLost(Reason::Resignation))
        } else {
            self.resign_until = now + RESIGN_CONFIRM_MS;
            Event::ResignAsked
        }
    }

    /// Plays the player's move `m`, if it is one the player has.
    fn move_for_player(&mut self, m: Move) -> Event {
        if !self.players_turn() || !self.position.legal_moves().as_slice().contains(&m) {
            return Event::CannotDoThat;
        }
        let capture = self.position.is_capture(m);
        self.selected = None;
        if let Some(ended) = self.play(m, true) {
            return ended;
        }
        Event::PlayerMoved { capture, check: self.position.in_check() }
    }

    fn confirm(&mut self) -> Event {
        if !self.players_turn() {
            return Event::NotYourTurn;
        }
        let here = self.position.board[self.cursor as usize];
        let own = here != EMPTY && is_white(here) == self.player_white;
        if let Some(from) = self.selected {
            if from == self.cursor {
                self.selected = None;
                return Event::PutBack;
            }
            if let Some(m) = self.targets().into_iter().find(|m| m.to == self.cursor) {
                if m.promotion != 0 {
                    // A pawn reaching the last rank: the player says what it becomes first.
                    self.promoting = Some(Promoting { from: m.from, to: m.to, choice: 0 });
                    return Event::PromotionAsked;
                }
                return self.move_for_player(m);
            }
            if !own {
                return Event::CannotDoThat;
            }
            // Another of the player's pieces: pick that one up instead.
        }
        if !own || !self.position.legal_moves().as_slice().iter().any(|m| m.from == self.cursor) {
            return Event::CannotDoThat;
        }
        self.selected = Some(self.cursor);
        Event::PickedUp
    }

    /// Plays `m` for the player or the opponent; returns the end of the game if this ends it.
    fn play(&mut self, m: Move, by_player: bool) -> Option<Event> {
        self.position = self.position.play(m);
        self.last_move = Some(m);
        self.moves.push(m);
        self.supplied = None;
        self.clocks[if by_player { 0 } else { 1 }] += self.increment_ms;
        self.reply_at = None;
        let key = self.position.key();
        self.history.push(key);
        let ending = match self.position.outcome() {
            Some(Outcome::Checkmate) if by_player => Ending::PlayerWon(Reason::Checkmate),
            Some(Outcome::Checkmate) => Ending::PlayerLost(Reason::Checkmate),
            Some(Outcome::Stalemate) => Ending::Draw(Reason::Stalemate),
            Some(Outcome::FiftyMoves) => Ending::Draw(Reason::FiftyMoves),
            Some(Outcome::InsufficientMaterial) => Ending::Draw(Reason::InsufficientMaterial),
            None if self.history.iter().filter(|&&k| k == key).count() >= 3 => Ending::Draw(Reason::Repetition),
            None => return None,
        };
        Some(self.end(ending))
    }

    fn end(&mut self, ending: Ending) -> Event {
        self.ending = Some(ending);
        self.selected = None;
        self.promoting = None;
        self.reply_at = None;
        Event::Ended(ending)
    }

    /// Lets time pass up to `now` (ms): runs the clock of the side to move and, when the opponent
    /// has thought long enough, plays its move.
    pub fn tick(&mut self, now: u64) -> Option<Event> {
        if self.ending.is_some() {
            return None;
        }
        let step = self.last_tick.map_or(0, |t| now.saturating_sub(t)).min(MAX_STEP_MS);
        self.last_tick = Some(now);
        let players_turn = self.players_turn();
        let clock = &mut self.clocks[if players_turn { 0 } else { 1 }];
        *clock = clock.saturating_sub(step);
        if *clock == 0 {
            return Some(self.end(if players_turn { Ending::PlayerLost(Reason::Time) } else { Ending::PlayerWon(Reason::Time) }));
        }
        if players_turn {
            return None;
        }
        let Some(at) = self.reply_at else {
            let thinking = self.thinking_time();
            self.reply_at = Some(now + thinking);
            return None;
        };
        if now < at {
            return None;
        }
        if self.giving_up {
            return Some(self.end(Ending::PlayerWon(Reason::Resignation)));
        }
        let m = match self.supplied.take() {
            Some(m) => m,
            // The engine is given a little longer; then the built-in opponent plays this move.
            None if self.engine && now < at + ENGINE_PATIENCE_MS => return None,
            None => {
                let seed = self.next_random();
                ai::choose(&self.position, self.level, seed)?
            }
        };
        let capture = self.position.is_capture(m);
        if let Some(ended) = self.play(m, false) {
            return Some(ended);
        }
        Some(Event::OpponentMoved { capture, check: self.position.in_check() })
    }

    /// How long the opponent takes over its next move (ms): quick in the opening, a few seconds
    /// later, and never a large share of what its clock has left.
    fn thinking_time(&mut self) -> u64 {
        let roll = self.next_random();
        let wanted = if self.history.len() <= 10 { 900 + roll % 1500 } else { 1500 + roll % 4500 };
        wanted.min(self.clocks[1] / 15).max(300)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEN_MINUTES: u64 = 600_000;

    /// Moves the cursor to `sq` and confirms, one press at a time.
    fn go(m: &mut Match, sq: u8, now: u64) -> Event {
        loop {
            let (cf, cr) = (file_of(m.cursor()), rank_of(m.cursor()));
            let (tf, tr) = (file_of(sq), rank_of(sq));
            let toward_h = if m.player_white() { Button::Right } else { Button::Left };
            let toward_a = if m.player_white() { Button::Left } else { Button::Right };
            let toward_8 = if m.player_white() { Button::Up } else { Button::Down };
            let toward_1 = if m.player_white() { Button::Down } else { Button::Up };
            let button = if cf < tf {
                toward_h
            } else if cf > tf {
                toward_a
            } else if cr < tr {
                toward_8
            } else if cr > tr {
                toward_1
            } else {
                return m.press(Button::Confirm, now).unwrap();
            };
            assert_eq!(m.press(button, now), Some(Event::Cursor));
        }
    }

    /// Runs time forward until the opponent has moved; returns the time then.
    fn wait_for_reply(m: &mut Match, mut now: u64) -> (u64, Event) {
        for _ in 0..200 {
            now += 100;
            if let Some(e) = m.tick(now) {
                return (now, e);
            }
        }
        panic!("the opponent never moved");
    }

    #[test]
    fn the_player_moves_with_the_cursor_and_the_opponent_answers() {
        let mut m = Match::new(true, 5, 42, TEN_MINUTES, 1000);
        assert_eq!(m.cursor(), 12);
        assert!(m.players_turn());
        assert_eq!(m.tick(1000), None);
        assert_eq!(m.press(Button::Confirm, 1000), Some(Event::PickedUp));
        assert_eq!(m.selected(), Some(12));
        let targets: Vec<u8> = m.targets().iter().map(|t| t.to).collect();
        assert_eq!(targets, [20, 28]);
        assert_eq!(go(&mut m, 28, 1100), Event::PlayerMoved { capture: false, check: false });
        assert_eq!(m.selected(), None);
        assert!(!m.players_turn());
        assert_eq!(m.press(Button::Confirm, 1200), Some(Event::NotYourTurn));

        let (now, event) = wait_for_reply(&mut m, 1200);
        assert!(matches!(event, Event::OpponentMoved { .. }));
        assert!(m.players_turn());
        // It took the opponent a moment, but not long in the opening.
        assert!((1500..4000).contains(&now), "replied at {now}");
        assert_eq!(m.position().fullmove, 2);
    }

    #[test]
    fn clocks_run_for_the_side_to_move_and_gain_the_increment() {
        let mut m = Match::new(true, 5, 7, TEN_MINUTES, 1000);
        assert_eq!(&m.clock_text(true), b"10:00");
        m.tick(0);
        m.tick(900);
        m.tick(1800);
        m.tick(2700);
        assert_eq!(m.seconds_left(true), 598);
        assert_eq!(m.seconds_left(false), 600);
        m.press(Button::Confirm, 2700);
        go(&mut m, 28, 2700);
        // 2.7 s spent, 1 s gained.
        assert_eq!(&m.clock_text(true), b"09:59");
        let (_, _) = wait_for_reply(&mut m, 2700);
        assert!(m.seconds_left(false) <= 600 && m.seconds_left(false) >= 598);
        // A long gap between ticks (a pause) costs one second at most.
        let before = m.seconds_left(true);
        m.tick(500_000);
        assert!(before - m.seconds_left(true) <= 1);
    }

    #[test]
    fn running_out_of_time_loses() {
        let mut m = Match::new(true, 5, 7, 3000, 0);
        let mut now = 0;
        let mut ended = None;
        while ended.is_none() && now < 10_000 {
            now += 500;
            ended = m.tick(now);
        }
        assert_eq!(ended, Some(Event::Ended(Ending::PlayerLost(Reason::Time))));
        assert_eq!(m.press(Button::Confirm, now), None);
        assert_eq!(m.tick(now + 500), None);
    }

    /// A game where the player, white, has a pawn on a7 about to promote, with b8 to take.
    fn about_to_promote() -> Match {
        let mut m = Match::new(true, 5, 7, TEN_MINUTES, 1000);
        m.position = Position::from_fen("1n2k3/P7/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        m.history = alloc::vec![m.position.key()];
        m
    }

    #[test]
    fn the_player_chooses_what_a_pawn_becomes() {
        let mut m = about_to_promote();
        assert_eq!(go(&mut m, 48, 0), Event::PickedUp);
        // One mark a square, whatever the pawn may become there.
        let targets: Vec<u8> = m.targets().iter().map(|t| t.to).collect();
        assert_eq!(targets.len(), 2);
        assert!(targets.contains(&56) && targets.contains(&57));
        assert_eq!(go(&mut m, 56, 0), Event::PromotionAsked);
        let asked = m.promoting().unwrap();
        assert_eq!((asked.from, asked.to, asked.piece()), (48, 56, QUEEN));
        // Shown down the file from the last rank.
        assert_eq!([asked.square(0), asked.square(1), asked.square(2), asked.square(3)], [56, 48, 40, 32]);
        // Nothing is played yet, and the board's cursor stays where it is.
        assert!(m.players_turn());
        assert_eq!(m.press(Button::Down, 0), Some(Event::Cursor));
        assert_eq!(m.cursor(), 56);
        assert_eq!(m.promoting().unwrap().piece(), KNIGHT);
        assert_eq!(m.press(Button::Up, 0), Some(Event::Cursor));
        assert_eq!(m.press(Button::Up, 0), Some(Event::Cursor));
        assert_eq!(m.promoting().unwrap().piece(), BISHOP);
        assert_eq!(m.press(Button::Left, 0), Some(Event::Cursor));
        assert_eq!(m.promoting().unwrap().piece(), ROOK);
        assert!(matches!(m.press(Button::Confirm, 0), Some(Event::PlayerMoved { capture: false, .. })));
        assert_eq!(m.promoting(), None);
        assert_eq!(m.position().board[56], ROOK);
        assert_eq!(m.last_move(), Some(Move { from: 48, to: 56, promotion: ROOK }));
        assert!(!m.players_turn());
    }

    #[test]
    fn a_promotion_can_be_taken_back_or_made_with_a_capture() {
        let mut m = about_to_promote();
        go(&mut m, 48, 0);
        assert_eq!(go(&mut m, 56, 0), Event::PromotionAsked);
        // Back to the picked-up pawn, which can go elsewhere.
        assert_eq!(m.press(Button::Cancel, 0), Some(Event::Cursor));
        assert_eq!(m.promoting(), None);
        assert_eq!(m.selected(), Some(48));
        assert_eq!(go(&mut m, 57, 0), Event::PromotionAsked);
        assert_eq!(m.promoting().unwrap().to, 57);
        // The first choice is the queen; taking the knight with it gives check along the rank.
        assert_eq!(m.press(Button::Confirm, 0), Some(Event::PlayerMoved { capture: true, check: true }));
        assert_eq!(m.position().board[57], QUEEN);
    }

    #[test]
    fn black_chooses_down_its_own_file_and_can_still_resign() {
        let mut m = Match::new(false, 5, 7, TEN_MINUTES, 1000);
        m.position = Position::from_fen("4k3/8/8/8/8/8/p7/4K3 b - - 0 1").unwrap();
        m.history = alloc::vec![m.position.key()];
        go(&mut m, 8, 0);
        assert_eq!(go(&mut m, 0, 0), Event::PromotionAsked);
        let asked = m.promoting().unwrap();
        assert_eq!([asked.square(0), asked.square(3)], [0, 24]);
        assert_eq!(m.press(Button::Resign, 0), Some(Event::ResignAsked));
        assert_eq!(m.press(Button::Resign, 100), Some(Event::Ended(Ending::PlayerLost(Reason::Resignation))));
        assert_eq!(m.promoting(), None);
    }

    #[test]
    fn resigning_takes_two_presses() {
        let mut m = Match::new(false, 5, 7, TEN_MINUTES, 1000);
        assert_eq!(m.press(Button::Resign, 1000), Some(Event::ResignAsked));
        // Too late: asks again.
        assert_eq!(m.press(Button::Resign, 1000 + RESIGN_CONFIRM_MS + 1), Some(Event::ResignAsked));
        assert_eq!(m.press(Button::Resign, 7000), Some(Event::Ended(Ending::PlayerLost(Reason::Resignation))));
        assert_eq!(m.ending(), Some(Ending::PlayerLost(Reason::Resignation)));
    }

    #[test]
    fn with_an_engine_the_opponent_plays_the_move_it_is_given() {
        let mut m = Match::new(true, 5, 42, TEN_MINUTES, 1000);
        m.set_engine(true);
        // Not while the player is to move.
        let a6 = Move { from: 48, to: 40, promotion: 0 };
        assert!(!m.awaiting());
        assert!(!m.supply(a6));
        m.press(Button::Confirm, 0);
        go(&mut m, 28, 0);
        assert_eq!(m.moves().len(), 1);
        assert!(m.awaiting());
        // Not a move that isn't legal, and only one move.
        assert!(!m.supply(Move { from: 48, to: 24, promotion: 0 }));
        assert!(m.supply(a6));
        assert!(!m.awaiting());
        assert!(!m.supply(a6));
        // It is played when the opponent has thought, not at once.
        assert_eq!(m.tick(100), None);
        assert_eq!(m.tick(200), None);
        let (now, event) = wait_for_reply(&mut m, 200);
        assert_eq!(event, Event::OpponentMoved { capture: false, check: false });
        assert!(now >= 1000, "replied at {now}");
        assert_eq!(m.last_move(), Some(a6));
        assert_eq!(m.moves(), [Move { from: 12, to: 28, promotion: 0 }, a6]);
    }

    #[test]
    fn an_opponent_that_gives_up_does_so_when_it_has_thought_and_the_player_wins() {
        let mut m = Match::new(true, 5, 42, TEN_MINUTES, 1000);
        m.set_engine(true);
        // Not while the player is to move.
        assert!(!m.give_up());
        m.press(Button::Confirm, 0);
        go(&mut m, 28, 0);
        assert!(m.give_up());
        // No move is wanted from the engine any more.
        assert!(!m.awaiting());
        assert!(!m.supply(Move { from: 48, to: 40, promotion: 0 }));
        assert_eq!(m.tick(100), None);
        let (now, event) = wait_for_reply(&mut m, 100);
        assert_eq!(event, Event::Ended(Ending::PlayerWon(Reason::Resignation)));
        assert!(now >= 1000, "gave up at {now}");
        assert_eq!(m.moves().len(), 1);
    }

    #[test]
    fn an_engine_that_stays_silent_is_replaced_by_the_built_in_opponent() {
        let mut m = Match::new(true, 5, 42, TEN_MINUTES, 1000);
        m.set_engine(true);
        m.press(Button::Confirm, 0);
        go(&mut m, 28, 0);
        // Nothing for as long as the engine is waited for…
        let mut now = 0;
        while now < ENGINE_PATIENCE_MS {
            now += 100;
            assert_eq!(m.tick(now), None, "moved at {now}");
        }
        // … then a move all the same.
        let (now, event) = wait_for_reply(&mut m, now);
        assert!(matches!(event, Event::OpponentMoved { .. }));
        assert!(now < ENGINE_PATIENCE_MS + 4000, "replied at {now}");

        // Turned off, there is no wait at all.
        m.press(Button::Confirm, now);
        let target = m.targets()[0].to;
        go(&mut m, target, now);
        m.set_engine(false);
        assert!(!m.awaiting());
        let (then, _) = wait_for_reply(&mut m, now);
        assert!(then - now < 4000, "took {}", then - now);
    }

    #[test]
    fn with_black_the_opponent_starts_and_the_cursor_is_turned() {
        let mut m = Match::new(false, 5, 9, TEN_MINUTES, 1000);
        assert!(!m.players_turn());
        assert_eq!(m.cursor(), 52);
        // "Up" on the screen is towards rank 1 for black.
        assert_eq!(m.press(Button::Up, 0), Some(Event::Cursor));
        assert_eq!(m.cursor(), 44);
        assert_eq!(m.press(Button::Right, 0), Some(Event::Cursor));
        assert_eq!(m.cursor(), 43);
        let (_, event) = wait_for_reply(&mut m, 0);
        assert!(matches!(event, Event::OpponentMoved { .. }));
        assert!(m.players_turn());
        assert!(m.last_move().is_some());
    }

    #[test]
    fn confirm_refuses_what_cannot_be_done() {
        let mut m = Match::new(true, 5, 7, TEN_MINUTES, 1000);
        // The rook on a1 has no move.
        assert_eq!(go(&mut m, 0, 0), Event::CannotDoThat);
        // An empty square, then the opponent's pawn.
        assert_eq!(go(&mut m, 27, 0), Event::CannotDoThat);
        assert_eq!(go(&mut m, 52, 0), Event::CannotDoThat);
        // Pick up the e-pawn, then the d-pawn instead, then put it back.
        assert_eq!(go(&mut m, 12, 0), Event::PickedUp);
        assert_eq!(go(&mut m, 11, 0), Event::PickedUp);
        assert_eq!(m.selected(), Some(11));
        assert_eq!(go(&mut m, 11, 0), Event::PutBack);
        assert_eq!(go(&mut m, 11, 0), Event::PickedUp);
        // A square the pawn can't reach.
        assert_eq!(go(&mut m, 35, 0), Event::CannotDoThat);
        assert_eq!(m.press(Button::Cancel, 0), Some(Event::PutBack));
        assert_eq!(m.press(Button::Cancel, 0), None);
        // The cursor stops at the edge.
        go(&mut m, 0, 0);
        assert_eq!(m.press(Button::Left, 0), None);
        assert_eq!(m.press(Button::Down, 0), None);
    }

    #[test]
    fn mating_the_opponent_wins_and_the_king_in_check_is_found() {
        let mut m = Match::new(true, 5, 7, TEN_MINUTES, 1000);
        // White to move mates with Ra8.
        m.position = Position::from_fen("6k1/5ppp/8/8/8/8/8/R3K3 w - - 0 1").unwrap();
        m.history = alloc::vec![m.position.key()];
        assert_eq!(go(&mut m, 0, 0), Event::PickedUp);
        assert_eq!(go(&mut m, 56, 0), Event::Ended(Ending::PlayerWon(Reason::Checkmate)));
        assert_eq!(m.checked_king(), Some(62));
        assert!(!m.players_turn());
    }

    #[test]
    fn a_pawn_on_the_last_rank_becomes_a_queen_on_a_second_confirm() {
        let mut m = Match::new(true, 5, 7, TEN_MINUTES, 1000);
        m.position = Position::from_fen("8/4P3/8/8/8/k7/8/4K3 w - - 0 1").unwrap();
        assert_eq!(go(&mut m, 52, 0), Event::PickedUp);
        assert_eq!(m.targets().len(), 1);
        assert_eq!(go(&mut m, 60, 0), Event::PromotionAsked);
        // The queen is the first choice: confirming again is all it takes.
        assert_eq!(m.press(Button::Confirm, 0), Some(Event::PlayerMoved { capture: false, check: false }));
        assert_eq!(m.position().board[60], QUEEN);
    }

    #[test]
    fn a_whole_game_against_the_opponent_reaches_an_end() {
        // The "player" here plays the opponent's own choice, so the game is engine against engine.
        let mut m = Match::new(true, 3, 11, TEN_MINUTES, 1000);
        let mut now = 0;
        for _ in 0..400 {
            if m.ending().is_some() {
                break;
            }
            if m.players_turn() {
                let pick = ai::choose(m.position(), 8, now).unwrap();
                assert_eq!(go(&mut m, pick.from, now), Event::PickedUp);
                let event = go(&mut m, pick.to, now);
                assert!(matches!(event, Event::PlayerMoved { .. } | Event::Ended(_)), "{event:?}");
            } else {
                let (t, _) = wait_for_reply(&mut m, now);
                now = t;
            }
        }
        assert!(m.ending().is_some() || m.position().fullmove > 100);
    }
}
