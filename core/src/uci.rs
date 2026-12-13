//! The words exchanged with a chess engine (UCI), and how the opponent's move is chosen from what
//! the engine says.
//!
//! The engine is Lc0 with a Maia network, asked to look at the position once (`go nodes 1`): what
//! comes back is, for each move, how often people of that strength play it. Always taking the
//! likeliest would make every pedestrian of a given strength play the same game; drawing each as
//! often as people play it would make an opponent far weaker than those people, who blunder now
//! and then but not all in the same game. So the move is drawn among the likely ones, a move
//! played twice as often being drawn four times as often: openings vary, and where one move
//! stands out it is nearly always the one played.

use alloc::string::String;
use alloc::vec::Vec;

use crate::chess::{Move, Position};

/// A move people play less often than this (hundredths of a percent) is never drawn: the rare
/// ones are mostly blunders, and an opponent that throws its queen away now and then is no fun.
pub const LIKELY: u32 = 1000;

/// `position startpos moves …`: the game so far, as the engine wants it (it looks at the last
/// few positions, not only the current one).
pub fn position_command(moves: &[Move], out: &mut String) {
    out.push_str("position startpos");
    if !moves.is_empty() {
        out.push_str(" moves");
    }
    for m in moves {
        let mut text = [0u8; 5];
        let n = m.write_uci(&mut text);
        out.push(' ');
        out.push_str(core::str::from_utf8(&text[..n]).unwrap_or(""));
    }
    out.push('\n');
}

/// The legal move written `text` (`e2e4`, `e7e8q`).
pub fn find_move(position: &Position, text: &str) -> Option<Move> {
    position.legal_moves().as_slice().iter().copied().find(|m| {
        let mut own = [0u8; 5];
        let n = m.write_uci(&mut own);
        &own[..n] == text.as_bytes()
    })
}

/// The move chosen, and what the engine thought of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub m: Move,
    /// How often people play it, in hundredths of a percent (0 when the engine didn't say).
    pub share: u32,
    /// It is the move people play most.
    pub first: bool,
}

/// What the engine said about one position.
#[derive(Default)]
pub struct Search {
    /// Each move it named and how often people play it (hundredths of a percent).
    candidates: Vec<(String, u32)>,
    best: Option<String>,
}

impl Search {
    pub fn new() -> Self {
        Self::default()
    }

    /// One line from the engine. `true`: that was its last word on this position.
    pub fn line(&mut self, line: &str) -> bool {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("bestmove") {
            self.best = rest.split_whitespace().next().map(String::from);
            return true;
        }
        // `info string e7e5  (322 ) N: 0 (+ 0) (P: 42.30%) …`; the last such line is about the
        // position itself (`node`).
        if let Some(rest) = line.strip_prefix("info string") {
            let name = rest.split_whitespace().next().unwrap_or("");
            if (4..=5).contains(&name.len()) && name.as_bytes()[0].is_ascii_lowercase() && name.as_bytes()[1].is_ascii_digit() {
                if let Some(share) = share(rest) {
                    self.candidates.push((String::from(name), share));
                }
            }
        }
        false
    }

    /// The opponent's move in `position`: drawn with `roll` among the moves people play at least
    /// [`LIKELY`] often, each weighing the square of how often it is played; or the engine's own
    /// choice when it named no such move.
    pub fn choose(&self, position: &Position, roll: u64) -> Option<Choice> {
        let best = self.best.as_deref().and_then(|text| find_move(position, text));
        let top = self.candidates.iter().map(|c| c.1).max().unwrap_or(0);
        let likely: Vec<(Move, u32)> =
            self.candidates.iter().filter(|c| c.1 >= LIKELY).filter_map(|c| find_move(position, &c.0).map(|m| (m, c.1))).collect();
        let weight = |share: u32| share as u64 * share as u64;
        let total: u64 = likely.iter().map(|c| weight(c.1)).sum();
        if total > 0 {
            let mut at = roll % total;
            for (m, share) in likely {
                if at < weight(share) {
                    return Some(Choice { m, share, first: share == top });
                }
                at -= weight(share);
            }
        }
        let m = best?;
        let mut text = [0u8; 5];
        let n = m.write_uci(&mut text);
        let share = self.candidates.iter().find(|c| c.0.as_bytes() == &text[..n]).map_or(0, |c| c.1);
        Some(Choice { m, share, first: share == top })
    }
}

/// The `(P: 42.30%)` of a line, in hundredths of a percent.
fn share(line: &str) -> Option<u32> {
    let after = &line[line.find("(P:")? + 3..];
    let number = after[..after.find('%')?].trim();
    let (whole, cents) = number.split_once('.').unwrap_or((number, "0"));
    let whole: u32 = whole.parse().ok()?;
    let mut digits = cents.bytes().filter(u8::is_ascii_digit).map(|b| (b - b'0') as u32);
    let cents = digits.next().unwrap_or(0) * 10 + digits.next().unwrap_or(0);
    Some(whole.min(100) * 100 + cents)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AFTER_E4: &str = "info depth 1 seldepth 1 time 10 nodes 1 score cp -115 tbhits 0 pv e7e5
info string h7h6  (400 ) N:       0 (+ 0) (P:  0.30%) (WL:  -.-----) (D: -.---) (M:  -.-) (Q: -0.04624) (U: 0.00519) (S: -0.04104) (V:  -.----)
info string e7e6  (317 ) N:       0 (+ 0) (P:  9.25%) (WL:  -.-----) (D: -.---) (M:  -.-) (Q: -0.04624) (U: 0.16147) (S:  0.11524) (V:  -.----)
info string d7d5  (293 ) N:       0 (+ 0) (P: 12.09%) (WL:  -.-----) (D: -.---) (M:  -.-) (Q: -0.04624) (U: 0.21100) (S:  0.16477) (V:  -.----)
info string c7c5  (264 ) N:       0 (+ 0) (P: 12.43%) (WL:  -.-----) (D: -.---) (M:  -.-) (Q: -0.04624) (U: 0.21686) (S:  0.17062) (V:  -.----)
info string e7e5  (322 ) N:       0 (+ 0) (P: 42.30%) (WL:  -.-----) (D: -.---) (M:  -.-) (Q: -0.04624) (U: 0.73813) (S:  0.69190) (V:  -.----)
info string node  (  20) N:       1 (+ 0) (P:  0.00%) (WL: -0.04391) (D: 0.038) (M:  0.0) (Q: -0.04391) (V: -0.0462)
bestmove e7e5";

    fn after_e4() -> (Position, Vec<Move>) {
        let start = Position::start();
        let e4 = find_move(&start, "e2e4").unwrap();
        (start.play(e4), alloc::vec![e4])
    }

    fn heard(text: &str) -> Search {
        let mut search = Search::new();
        let mut done = false;
        for line in text.lines() {
            assert!(!done, "a line after the last word");
            done = search.line(line);
        }
        assert!(done);
        search
    }

    fn written(m: Move) -> String {
        let mut text = [0u8; 5];
        let n = m.write_uci(&mut text);
        String::from_utf8(text[..n].to_vec()).unwrap()
    }

    #[test]
    fn the_game_so_far_is_told_from_the_start() {
        let mut out = String::new();
        position_command(&[], &mut out);
        assert_eq!(out, "position startpos\n");
        let (_, moves) = after_e4();
        out.clear();
        position_command(&moves, &mut out);
        assert_eq!(out, "position startpos moves e2e4\n");
    }

    #[test]
    fn only_legal_moves_are_found() {
        let start = Position::start();
        assert!(find_move(&start, "g1f3").is_some());
        assert!(find_move(&start, "e2e5").is_none());
        assert!(find_move(&start, "node").is_none());
        let promoting = Position::from_fen("8/P6k/8/8/8/8/8/K7 w - - 0 1").unwrap();
        assert_eq!(find_move(&promoting, "a7a8q").map(|m| m.promotion), Some(crate::chess::QUEEN));
        assert!(find_move(&promoting, "a7a8").is_none());
    }

    #[test]
    fn shares_are_read_in_hundredths_of_a_percent() {
        assert_eq!(share("e7e5 (322 ) N: 0 (P: 42.30%) (Q: 1)"), Some(4230));
        assert_eq!(share("h7h6 (P:  0.30%)"), Some(30));
        assert_eq!(share("a7a6 (P:100.00%)"), Some(10000));
        assert_eq!(share("a7a6 (P: 7%)"), Some(700));
        assert_eq!(share("a7a6 (Q: 7%)"), None);
    }

    #[test]
    fn the_move_is_drawn_among_the_likely_ones_the_likelier_the_oftener() {
        let (position, _) = after_e4();
        let search = heard(AFTER_E4);
        // d5 (12.09 %), c5 (12.43 %) and e5 (42.30 %), in the order they were named; e6 (9.25 %)
        // and h6 are never played.
        let (d5, c5, e5) = (1209u64 * 1209, 1243u64 * 1243, 4230u64 * 4230);
        let drawn = |roll: u64| {
            let choice = search.choose(&position, roll).unwrap();
            (written(choice.m), choice.share, choice.first)
        };
        assert_eq!(drawn(0), (String::from("d7d5"), 1209, false));
        assert_eq!(drawn(d5 - 1).0, "d7d5");
        assert_eq!(drawn(d5), (String::from("c7c5"), 1243, false));
        assert_eq!(drawn(d5 + c5 - 1).0, "c7c5");
        assert_eq!(drawn(d5 + c5), (String::from("e7e5"), 4230, true));
        assert_eq!(drawn(d5 + c5 + e5 - 1).0, "e7e5");
        assert_eq!(drawn(d5 + c5 + e5).0, "d7d5");
        // e5 six times in seven.
        assert!(e5 * 7 > (d5 + c5 + e5) * 6 - e5);
    }

    #[test]
    fn without_shares_the_engine_s_own_choice_is_played() {
        let (position, _) = after_e4();
        let choice = heard("info depth 1 pv e7e5\nbestmove e7e5 ponder g1f3").choose(&position, 99).unwrap();
        assert_eq!(written(choice.m), "e7e5");
        // Shares too small to draw from: again the engine's choice.
        let choice = heard("info string e7e5 (1) (P: 6.00%)\ninfo string h7h6 (2) (P: 5.00%)\nbestmove e7e5").choose(&position, 3).unwrap();
        assert_eq!((written(choice.m).as_str(), choice.share, choice.first), ("e7e5", 600, true));
    }

    #[test]
    fn a_move_that_is_not_legal_is_not_played() {
        let (position, _) = after_e4();
        assert_eq!(heard("bestmove e2e4").choose(&position, 0), None);
        assert_eq!(heard("bestmove (none)").choose(&position, 0), None);
    }
}
