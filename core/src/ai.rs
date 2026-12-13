//! A small built-in opponent, for when no stronger engine is at hand.
//!
//! It looks two half-moves ahead (its move and the best reply), counts material and how well the
//! pieces stand, and blurs its judgement by an amount that falls as `level` rises: a low level
//! plays a casual, error-prone game, a high one rarely hangs a piece. It is not strong, and is
//! meant to be replaced by a human-like engine.

use crate::chess::{file_of, is_white, kind, rank_of, Move, Outcome, Position, BISHOP, KING, KNIGHT, PAWN, QUEEN, ROOK};

const MATE: i32 = 100_000;

fn piece_value(k: u8) -> i32 {
    match k {
        PAWN => 100,
        KNIGHT => 320,
        BISHOP => 330,
        ROOK => 500,
        QUEEN => 900,
        _ => 0,
    }
}

/// The position's worth for the side to move, in hundredths of a pawn.
fn evaluate(p: &Position) -> i32 {
    let mut score = 0;
    for sq in 0..64u8 {
        let piece = p.board[sq as usize];
        if piece == 0 {
            continue;
        }
        let white = is_white(piece);
        let (file, rank) = (file_of(sq) as i32, rank_of(sq) as i32);
        // 0 at the edge, 3 in the middle, on each axis.
        let centre = (3 - (2 * file - 7).abs() / 2) + (3 - (2 * rank - 7).abs() / 2);
        let advance = if white { rank } else { 7 - rank };
        let place = match kind(piece) {
            PAWN => advance * 6 + if (2..6).contains(&file) { 8 } else { 0 },
            KNIGHT | BISHOP => centre * 6,
            QUEEN => centre * 2,
            // Kept at home while there is something to hide from.
            KING => -advance * 8,
            _ => 0,
        };
        let value = piece_value(kind(piece)) + place;
        score += if white { value } else { -value };
    }
    if p.white_to_move {
        score
    } else {
        -score
    }
}

/// The worth of `p` for the side to move, looking `depth` half-moves ahead.
fn search(p: &Position, depth: u32, mut alpha: i32, beta: i32) -> i32 {
    match p.outcome() {
        Some(Outcome::Checkmate) => return -MATE - depth as i32,
        Some(_) => return 0,
        None => {}
    }
    if depth == 0 {
        return evaluate(p);
    }
    let moves = p.legal_moves();
    let mut best = -MATE * 2;
    for &m in moves.as_slice() {
        let score = -search(&p.play(m), depth - 1, -beta, -alpha);
        if score > best {
            best = score;
        }
        if best > alpha {
            alpha = best;
        }
        if alpha >= beta {
            break;
        }
    }
    best
}

fn next_random(state: &mut u64) -> u64 {
    // xorshift64*
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    state.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// The move the opponent plays in `p`, or `None` when the game is over. `level` runs from 0
/// (careless) to 10 (as careful as it gets); `seed` makes two games differ.
pub fn choose(p: &Position, level: u8, seed: u64) -> Option<Move> {
    let moves = p.legal_moves();
    let mut state = seed | 1;
    let noise = (10 - level.min(10) as i32) * 30;
    let mut best: Option<(i32, Move)> = None;
    for &m in moves.as_slice() {
        let mut score = -search(&p.play(m), 1, -MATE * 2, MATE * 2);
        // A mate is never blurred away.
        if score.abs() < MATE && noise > 0 {
            score += (next_random(&mut state) % (2 * noise as u64 + 1)) as i32 - noise;
        }
        if best.map_or(true, |(b, _)| score > b) {
            best = Some((score, m));
        }
    }
    best.map(|(_, m)| m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uci(m: Move) -> String {
        let mut b = [0u8; 5];
        let n = m.write_uci(&mut b);
        String::from_utf8_lossy(&b[..n]).into_owned()
    }

    #[test]
    fn takes_a_free_queen() {
        let p = Position::from_fen("4k3/8/8/3q4/4P3/8/8/4K3 w - - 0 1").unwrap();
        assert_eq!(uci(choose(&p, 10, 1).unwrap()), "e4d5");
    }

    #[test]
    fn mates_in_one_at_any_level() {
        let p = Position::from_fen("6k1/5ppp/8/8/8/8/8/R3K3 w - - 0 1").unwrap();
        for level in [0, 5, 10] {
            assert_eq!(uci(choose(&p, level, 7).unwrap()), "a1a8");
        }
    }

    #[test]
    fn does_not_hang_the_queen_when_careful() {
        // The queen is attacked by a pawn; a careful player moves it or takes.
        let p = Position::from_fen("4k3/8/8/8/3p4/4Q3/8/4K3 w - - 0 1").unwrap();
        let m = choose(&p, 10, 3).unwrap();
        let next = p.play(m);
        // Black must not be able to take the queen for nothing.
        let queen_gone = next.legal_moves().as_slice().iter().any(|&r| {
            let after = next.play(r);
            !after.board.iter().any(|&x| x == QUEEN)
        });
        assert!(!queen_gone, "hung the queen with {}", uci(m));
    }

    #[test]
    fn plays_a_whole_game_against_itself() {
        let mut p = Position::start();
        let mut plies = 0;
        while p.outcome().is_none() && plies < 300 {
            let m = choose(&p, 5, 1000 + plies).expect("a move while the game goes on");
            assert!(p.legal_moves().as_slice().contains(&m));
            p = p.play(m);
            plies += 1;
        }
        assert!(plies > 10);
    }

    #[test]
    fn has_no_move_when_the_game_is_over() {
        let mated = Position::from_fen("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3").unwrap();
        assert!(choose(&mated, 5, 1).is_none());
    }
}
