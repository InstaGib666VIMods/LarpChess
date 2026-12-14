//! When the opponent gives a lost game up.
//!
//! People resign when they are a lot of material behind, see nothing for it, and have had a few
//! moves to take it in; the stronger they are, the sooner. So does the opponent here: at each of
//! its turns it is told how far behind it is on the board and how the engine sees the game for it
//! ([`crate::uci::Choice::outlook`]), and after enough hopeless turns in a row it gives up.

use crate::chess::{is_white, kind, Position, EMPTY};

/// What a piece is worth, by kind: pawn 1, knight and bishop 3, rook 5, queen 9.
const WORTH: [i32; 7] = [0, 1, 3, 3, 5, 9, 0];

/// How much more the side to move has on the board than the other, in pawns.
pub fn ahead(position: &Position) -> i32 {
    let white: i32 = position.board.iter().filter(|&&p| p != EMPTY).map(|&p| WORTH[kind(p) as usize] * if is_white(p) { 1 } else { -1 }).sum();
    if position.white_to_move {
        white
    } else {
        -white
    }
}

/// How much it takes for an opponent to give up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nerve {
    /// Behind by at least this much on the board, in pawns,
    pub behind: i32,
    /// with the game seen as no better than this (thousandths, -1000 lost),
    pub outlook: i32,
    /// for this many of its turns in a row.
    pub turns: u8,
}

impl Nerve {
    /// A player of this strength: the strong give up a rook behind, the weak play on until they
    /// are a queen behind, and take longer to admit it.
    ///
    /// Measured over games of each network against itself playing carelessly (the test in
    /// `engine.rs`): of the games these would have cut short, about nine in ten were lost anyway,
    /// the others drawn, and one in a hundred won. The weakest network never sees a game as
    /// worse than about -850, even a queen behind with nothing for it (seen in a game against a
    /// player), hence the milder outlook asked of the weak.
    pub fn of(rating: u32) -> Self {
        match rating {
            1600.. => Self { behind: 5, outlook: -800, turns: 2 },
            1100.. => Self { behind: 7, outlook: -800, turns: 3 },
            _ => Self { behind: 9, outlook: -700, turns: 3 },
        }
    }
}

/// Counts the opponent's hopeless turns.
#[derive(Clone, Copy, Debug, Default)]
pub struct Despair {
    turns: u8,
}

impl Despair {
    pub const fn new() -> Self {
        Self { turns: 0 }
    }

    /// The opponent is to move in `position`, which the engine sees as `outlook` for it (`None`:
    /// it didn't say, and then nothing is given up). `true`: it gives up now.
    pub fn look(&mut self, position: &Position, outlook: Option<i32>, nerve: Nerve) -> bool {
        let hopeless = outlook.is_some_and(|o| o <= nerve.outlook) && -ahead(position) >= nerve.behind;
        self.turns = if hopeless { self.turns.saturating_add(1) } else { 0 };
        self.turns >= nerve.turns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUEEN_DOWN: &str = "rnb1kbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 3";

    #[test]
    fn what_is_on_the_board_is_counted_for_the_side_to_move() {
        assert_eq!(ahead(&Position::start()), 0);
        assert_eq!(ahead(&Position::from_fen(QUEEN_DOWN).unwrap()), -9);
        assert_eq!(ahead(&Position::from_fen(&QUEEN_DOWN.replace(" b ", " w ")).unwrap()), 9);
    }

    #[test]
    fn a_queen_behind_and_seeing_nothing_for_it_the_strong_give_up_after_two_turns() {
        let lost = Position::from_fen(QUEEN_DOWN).unwrap();
        let mut despair = Despair::new();
        assert!(!despair.look(&lost, Some(-950), Nerve::of(1800)));
        assert!(despair.look(&lost, Some(-950), Nerve::of(1800)));
    }

    #[test]
    fn the_weak_take_longer_and_a_rook_behind_is_not_enough_for_them() {
        let lost = Position::from_fen(QUEEN_DOWN).unwrap();
        let mut despair = Despair::new();
        for _ in 0..2 {
            assert!(!despair.look(&lost, Some(-750), Nerve::of(600)));
        }
        assert!(despair.look(&lost, Some(-750), Nerve::of(600)));
        let rook_down = Position::from_fen("1nbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQk - 0 3").unwrap();
        let mut despair = Despair::new();
        for _ in 0..10 {
            assert!(!despair.look(&rook_down, Some(-950), Nerve::of(600)));
            assert!(!despair.look(&rook_down, Some(-950), Nerve::of(1300)));
        }
        let mut despair = Despair::new();
        despair.look(&rook_down, Some(-950), Nerve::of(1900));
        assert!(despair.look(&rook_down, Some(-950), Nerve::of(1900)));
    }

    /// A game played against the weakest opponent: how it saw each of its last turns, a queen
    /// and more behind from the fourth of these on.
    #[test]
    fn the_weakest_opponent_gives_up_a_game_it_was_seen_to_play_on() {
        let lost = Position::from_fen(QUEEN_DOWN).unwrap();
        let rook_down = Position::from_fen("1nbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQk - 0 3").unwrap();
        let mut despair = Despair::new();
        for outlook in [-654, -681, -720] {
            assert!(!despair.look(&rook_down, Some(outlook), Nerve::of(600)));
        }
        assert!(!despair.look(&lost, Some(-823), Nerve::of(600)));
        assert!(!despair.look(&lost, Some(-769), Nerve::of(600)));
        assert!(despair.look(&lost, Some(-772), Nerve::of(600)));
    }

    #[test]
    fn a_turn_with_hope_starts_the_count_again_and_no_outlook_gives_nothing_up() {
        let lost = Position::from_fen(QUEEN_DOWN).unwrap();
        let mut despair = Despair::new();
        assert!(!despair.look(&lost, Some(-950), Nerve::of(1800)));
        // A queen behind but with an attack going: the engine sees a game.
        assert!(!despair.look(&lost, Some(-300), Nerve::of(1800)));
        assert!(!despair.look(&lost, Some(-950), Nerve::of(1800)));
        assert!(despair.look(&lost, Some(-950), Nerve::of(1800)));
        let mut despair = Despair::new();
        for _ in 0..10 {
            assert!(!despair.look(&lost, None, Nerve::of(1800)));
        }
    }
}
