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
//!
//! There is no network for people weaker than the weakest one learnt from. A weaker opponent is
//! that network played with less [`Care`]: some of its moves are drawn as often as people play
//! them, the rare ones too (a lapse), and some are any move somebody played there (a slip). Its
//! mistakes stay the ones people make.

use alloc::string::String;
use alloc::vec::Vec;

use crate::chess::{Move, Position};

/// A move people play less often than this (hundredths of a percent) is never drawn: the rare
/// ones are mostly blunders, and an opponent that throws its queen away now and then is no fun.
pub const LIKELY: u32 = 1000;
/// A careless opponent draws among the moves played at least this often, and slips to any move
/// played at least that often (hundredths of a percent).
const RARE: u32 = 100;
const EVER: u32 = 30;

/// How carefully the opponent chooses among the moves the engine says people play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Care {
    /// Out of a thousand moves, how many are lapses: drawn among the moves played at least
    /// [`RARE`] often, each as often as people play it, blunders included.
    lapses: u32,
    /// Out of a thousand moves, how many are slips: any move played at least [`EVER`] often, all
    /// as likely as one another.
    slips: u32,
}

impl Care {
    /// As people of the network's strength play.
    pub const FULL: Care = Care { lapses: 0, slips: 0 };

    /// Weaker than the network: `lapses` and `slips` moves in a thousand (a thousand in all at
    /// most), the rest played with all its care.
    pub const fn less(lapses: u32, slips: u32) -> Care {
        Care { lapses, slips }
    }
}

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
    /// How the engine sees the game for the side to move, in thousandths: 1000 won, 0 level,
    /// -1000 lost (`None` when it didn't say).
    pub outlook: Option<i32>,
}

/// What the engine said about one position.
#[derive(Default)]
pub struct Search {
    /// Each move it named and how often people play it (hundredths of a percent).
    candidates: Vec<(String, u32)>,
    best: Option<String>,
    /// How it sees the game for the side to move, in thousandths.
    outlook: Option<i32>,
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
            } else if name == "node" {
                self.outlook = outlook(rest);
            }
        }
        false
    }

    /// The opponent's move in `position`: drawn with `roll` among the moves people play often
    /// enough for its `care` ([`LIKELY`] with all of it), each weighing how often it is played
    /// (the square of it with all its care); or the engine's own choice when it named no such
    /// move.
    pub fn choose(&self, position: &Position, roll: u64, care: Care) -> Option<Choice> {
        let best = self.best.as_deref().and_then(|text| find_move(position, text));
        let outlook = self.outlook;
        let top = self.candidates.iter().map(|c| c.1).max().unwrap_or(0);
        let played = |floor: u32| -> Vec<(Move, u32)> {
            self.candidates.iter().filter(|c| c.1 >= floor).filter_map(|c| find_move(position, &c.0).map(|m| (m, c.1))).collect()
        };
        // With all its care the whole of `roll` draws the move, as it always did; else its last
        // three digits say which kind of move this one is.
        let (kind, roll) = if care == Care::FULL { (u64::MAX, roll) } else { (roll % 1000, roll / 1000) };
        let slip = kind < care.slips as u64;
        let careful = kind >= care.slips as u64 + care.lapses as u64;
        if slip {
            let any = played(EVER);
            if !any.is_empty() {
                let (m, share) = any[(roll % any.len() as u64) as usize];
                return Some(Choice { m, share, first: share == top, outlook });
            }
        }
        let likely = played(if careful { LIKELY } else { RARE });
        let weight = |share: u32| if careful { share as u64 * share as u64 } else { share as u64 };
        let total: u64 = likely.iter().map(|c| weight(c.1)).sum();
        if total > 0 {
            let mut at = roll % total;
            for (m, share) in likely {
                if at < weight(share) {
                    return Some(Choice { m, share, first: share == top, outlook });
                }
                at -= weight(share);
            }
        }
        let m = best?;
        let mut text = [0u8; 5];
        let n = m.write_uci(&mut text);
        let share = self.candidates.iter().find(|c| c.0.as_bytes() == &text[..n]).map_or(0, |c| c.1);
        Some(Choice { m, share, first: share == top, outlook })
    }
}

/// The `(V: -0.0462)` of the line about the position itself, in thousandths.
fn outlook(line: &str) -> Option<i32> {
    let after = &line[line.find("(V:")? + 3..];
    let number = after[..after.find(')')?].trim();
    let (negative, number) = match number.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, number),
    };
    let (whole, part) = number.split_once('.').unwrap_or((number, "0"));
    let whole: i32 = whole.parse().ok()?;
    let mut digits = part.bytes().filter(u8::is_ascii_digit).map(|b| (b - b'0') as i32);
    let thousandths = digits.next().unwrap_or(0) * 100 + digits.next().unwrap_or(0) * 10 + digits.next().unwrap_or(0);
    let value = (whole.min(1) * 1000 + thousandths).min(1000);
    Some(if negative { -value } else { value })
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
            let choice = search.choose(&position, roll, Care::FULL).unwrap();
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
    fn with_less_care_the_rare_moves_are_played_too_and_some_moves_are_slips() {
        let (position, _) = after_e4();
        let search = heard(AFTER_E4);
        // Every move a lapse: e6 (9.25 %) is played now, as often as people play it; h6 (0.30 %)
        // is not.
        let care = Care::less(1000, 0);
        let total = 925 + 1209 + 1243 + 4230u64;
        let mut seen = alloc::collections::BTreeMap::new();
        for roll in 0..total {
            *seen.entry(written(search.choose(&position, roll * 1000, care).unwrap().m)).or_insert(0u64) += 1;
        }
        assert_eq!(seen.get("e7e6"), Some(&925));
        assert_eq!(seen.get("e7e5"), Some(&4230));
        assert_eq!(seen.get("h7h6"), None);
        // Slipping (300 moves in a thousand here): any move somebody played, h6 as likely as e5.
        let care = Care::less(200, 300);
        let slip = |pick: u64| written(search.choose(&position, pick * 1000 + 299, care).unwrap().m);
        assert_eq!([slip(0), slip(1), slip(2), slip(3), slip(4), slip(5)].map(|m| m.len()), [4; 6]);
        assert_eq!(slip(0), "h7h6");
        assert_eq!(slip(4), "e7e5");
        assert_eq!(slip(5), "h7h6");
        // From 300 to 499 a lapse: drawn as above.
        let drawn = written(search.choose(&position, 925 * 1000 + 300, care).unwrap().m);
        assert_eq!(drawn, "d7d5");
        assert_eq!(written(search.choose(&position, 924 * 1000 + 499, care).unwrap().m), "e7e6");
        // From 500 on, with all its care: e6 is never played, the first is d5.
        assert_eq!(written(search.choose(&position, 500, care).unwrap().m), "d7d5");
        assert_eq!(written(search.choose(&position, 1209 * 1209 * 1000 + 999, care).unwrap().m), "c7c5");
    }

    #[test]
    fn without_shares_the_engine_s_own_choice_is_played() {
        let (position, _) = after_e4();
        let choice = heard("info depth 1 pv e7e5\nbestmove e7e5 ponder g1f3").choose(&position, 99, Care::FULL).unwrap();
        assert_eq!(written(choice.m), "e7e5");
        // Shares too small to draw from: again the engine's choice.
        let choice = heard("info string e7e5 (1) (P: 6.00%)\ninfo string h7h6 (2) (P: 5.00%)\nbestmove e7e5").choose(&position, 3, Care::FULL).unwrap();
        assert_eq!((written(choice.m).as_str(), choice.share, choice.first), ("e7e5", 600, true));
    }

    #[test]
    fn how_the_engine_sees_the_game_is_heard_too() {
        let (position, _) = after_e4();
        assert_eq!(heard(AFTER_E4).choose(&position, 0, Care::FULL).unwrap().outlook, Some(-46));
        assert_eq!(outlook("node  (  20) N: 1 (+ 0) (P:  0.00%) (WL: -0.9) (D: 0.038) (M:  0.0) (Q: -0.9) (V: -0.9731)"), Some(-973));
        assert_eq!(outlook("node  (  20) N: 1 (V:  0.5)"), Some(500));
        assert_eq!(outlook("node  (  20) N: 1 (V: -1.0000)"), Some(-1000));
        assert_eq!(outlook("node  (  20) N: 1 (V:  -.----)"), None);
        let silent = AFTER_E4.lines().filter(|line| !line.contains("node")).collect::<Vec<_>>().join("\n");
        assert_eq!(heard(&silent).choose(&position, 0, Care::FULL).unwrap().outlook, None);
    }

    #[test]
    fn a_move_that_is_not_legal_is_not_played() {
        let (position, _) = after_e4();
        assert_eq!(heard("bestmove e2e4").choose(&position, 0, Care::FULL), None);
        assert_eq!(heard("bestmove (none)").choose(&position, 0, Care::FULL), None);
    }
}
