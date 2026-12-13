//! The rules of chess: positions, legal moves, and how a game ends.
//!
//! Squares are numbered 0..64 from a1 (0) along the first rank to h1 (7), up to h8 (63).

/// A piece kind; the numbers are the low three bits of a square's byte.
pub const PAWN: u8 = 1;
pub const KNIGHT: u8 = 2;
pub const BISHOP: u8 = 3;
pub const ROOK: u8 = 4;
pub const QUEEN: u8 = 5;
pub const KING: u8 = 6;
/// Set on a square's byte for a black piece.
pub const BLACK: u8 = 8;
pub const EMPTY: u8 = 0;

const CASTLE_WK: u8 = 1;
const CASTLE_WQ: u8 = 2;
const CASTLE_BK: u8 = 4;
const CASTLE_BQ: u8 = 8;

pub fn kind(piece: u8) -> u8 {
    piece & 7
}

pub fn is_white(piece: u8) -> bool {
    piece != EMPTY && piece & BLACK == 0
}

pub fn file_of(sq: u8) -> i8 {
    (sq % 8) as i8
}

pub fn rank_of(sq: u8) -> i8 {
    (sq / 8) as i8
}

fn square(file: i8, rank: i8) -> Option<u8> {
    ((0..8).contains(&file) && (0..8).contains(&rank)).then(|| (rank * 8 + file) as u8)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub from: u8,
    pub to: u8,
    /// The piece kind a pawn becomes on the last rank, else 0.
    pub promotion: u8,
}

impl Move {
    /// The move as engines write it: `e2e4`, `e7e8q`. Returns the text's length.
    pub fn write_uci(self, out: &mut [u8; 5]) -> usize {
        out[0] = b'a' + (self.from % 8);
        out[1] = b'1' + (self.from / 8);
        out[2] = b'a' + (self.to % 8);
        out[3] = b'1' + (self.to / 8);
        match self.promotion {
            QUEEN => out[4] = b'q',
            ROOK => out[4] = b'r',
            BISHOP => out[4] = b'b',
            KNIGHT => out[4] = b'n',
            _ => return 4,
        }
        5
    }
}

/// Up to 256 moves, without allocating (no position has more than 218).
#[derive(Clone)]
pub struct MoveList {
    moves: [Move; 256],
    len: usize,
}

impl MoveList {
    pub fn new() -> Self {
        Self { moves: [Move { from: 0, to: 0, promotion: 0 }; 256], len: 0 }
    }

    fn push(&mut self, m: Move) {
        if self.len < self.moves.len() {
            self.moves[self.len] = m;
            self.len += 1;
        }
    }

    pub fn as_slice(&self) -> &[Move] {
        &self.moves[..self.len]
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl Default for MoveList {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The side to move is checkmated.
    Checkmate,
    Stalemate,
    FiftyMoves,
    InsufficientMaterial,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub board: [u8; 64],
    pub white_to_move: bool,
    castling: u8,
    /// The square a pawn just skipped, where it can be taken en passant.
    en_passant: Option<u8>,
    /// Half-moves since a capture or a pawn move.
    pub halfmove_clock: u16,
    pub fullmove: u16,
}

const KNIGHT_STEPS: [(i8, i8); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
const KING_STEPS: [(i8, i8); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
const ROOK_DIRS: [(i8, i8); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
const BISHOP_DIRS: [(i8, i8); 4] = [(1, 1), (-1, 1), (-1, -1), (1, -1)];

impl Position {
    pub fn start() -> Self {
        let mut board = [EMPTY; 64];
        let back = [ROOK, KNIGHT, BISHOP, QUEEN, KING, BISHOP, KNIGHT, ROOK];
        for (file, piece) in back.iter().enumerate() {
            board[file] = *piece;
            board[8 + file] = PAWN;
            board[48 + file] = PAWN | BLACK;
            board[56 + file] = *piece | BLACK;
        }
        Self { board, white_to_move: true, castling: 15, en_passant: None, halfmove_clock: 0, fullmove: 1 }
    }

    /// A position from its FEN text; `None` if the text isn't one.
    pub fn from_fen(fen: &str) -> Option<Self> {
        let mut parts = fen.split_ascii_whitespace();
        let mut board = [EMPTY; 64];
        let (mut file, mut rank) = (0i8, 7i8);
        for c in parts.next()?.bytes() {
            match c {
                b'/' => {
                    file = 0;
                    rank -= 1;
                }
                b'1'..=b'8' => file += (c - b'0') as i8,
                _ => {
                    let piece = match c.to_ascii_lowercase() {
                        b'p' => PAWN,
                        b'n' => KNIGHT,
                        b'b' => BISHOP,
                        b'r' => ROOK,
                        b'q' => QUEEN,
                        b'k' => KING,
                        _ => return None,
                    };
                    let sq = square(file, rank)?;
                    board[sq as usize] = if c.is_ascii_lowercase() { piece | BLACK } else { piece };
                    file += 1;
                }
            }
        }
        let white_to_move = match parts.next()? {
            "w" => true,
            "b" => false,
            _ => return None,
        };
        let mut castling = 0;
        for c in parts.next().unwrap_or("-").bytes() {
            castling |= match c {
                b'K' => CASTLE_WK,
                b'Q' => CASTLE_WQ,
                b'k' => CASTLE_BK,
                b'q' => CASTLE_BQ,
                _ => 0,
            };
        }
        let en_passant = match parts.next().unwrap_or("-").as_bytes() {
            [f @ b'a'..=b'h', r @ b'1'..=b'8'] => square((f - b'a') as i8, (r - b'1') as i8),
            _ => None,
        };
        let halfmove_clock = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let fullmove = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
        Some(Self { board, white_to_move, castling, en_passant, halfmove_clock, fullmove })
    }

    /// Writes the position's FEN text into `out` and returns its length (at most 90 bytes).
    pub fn write_fen(&self, out: &mut [u8; 96]) -> usize {
        let mut n = 0;
        let mut put = |b: u8, n: &mut usize| {
            out[*n] = b;
            *n += 1;
        };
        for rank in (0..8).rev() {
            let mut gap = 0u8;
            for file in 0..8 {
                let piece = self.board[rank * 8 + file];
                if piece == EMPTY {
                    gap += 1;
                    continue;
                }
                if gap > 0 {
                    put(b'0' + gap, &mut n);
                    gap = 0;
                }
                let letter = b"?pnbrqk"[kind(piece) as usize];
                put(if is_white(piece) { letter.to_ascii_uppercase() } else { letter }, &mut n);
            }
            if gap > 0 {
                put(b'0' + gap, &mut n);
            }
            if rank > 0 {
                put(b'/', &mut n);
            }
        }
        put(b' ', &mut n);
        put(if self.white_to_move { b'w' } else { b'b' }, &mut n);
        put(b' ', &mut n);
        if self.castling == 0 {
            put(b'-', &mut n);
        } else {
            for (bit, letter) in [(CASTLE_WK, b'K'), (CASTLE_WQ, b'Q'), (CASTLE_BK, b'k'), (CASTLE_BQ, b'q')] {
                if self.castling & bit != 0 {
                    put(letter, &mut n);
                }
            }
        }
        put(b' ', &mut n);
        match self.en_passant {
            Some(sq) => {
                put(b'a' + sq % 8, &mut n);
                put(b'1' + sq / 8, &mut n);
            }
            None => put(b'-', &mut n),
        }
        for number in [self.halfmove_clock, self.fullmove] {
            put(b' ', &mut n);
            let mut digits = [0u8; 5];
            let mut count = 0;
            let mut v = number;
            loop {
                digits[count] = b'0' + (v % 10) as u8;
                count += 1;
                v /= 10;
                if v == 0 {
                    break;
                }
            }
            for d in digits[..count].iter().rev() {
                put(*d, &mut n);
            }
        }
        n
    }

    fn king_square(&self, white: bool) -> Option<u8> {
        let king = if white { KING } else { KING | BLACK };
        self.board.iter().position(|&p| p == king).map(|i| i as u8)
    }

    /// Whether a piece of the given colour attacks `sq`.
    pub fn is_attacked(&self, sq: u8, by_white: bool) -> bool {
        let (file, rank) = (file_of(sq), rank_of(sq));
        let own = |piece: u8| piece != EMPTY && is_white(piece) == by_white;
        // Pawns attack diagonally forward, so the attacker stands one rank behind.
        let pawn_rank = if by_white { rank - 1 } else { rank + 1 };
        for df in [-1, 1] {
            if let Some(s) = square(file + df, pawn_rank) {
                let p = self.board[s as usize];
                if own(p) && kind(p) == PAWN {
                    return true;
                }
            }
        }
        for (df, dr) in KNIGHT_STEPS {
            if let Some(s) = square(file + df, rank + dr) {
                let p = self.board[s as usize];
                if own(p) && kind(p) == KNIGHT {
                    return true;
                }
            }
        }
        for (df, dr) in KING_STEPS {
            if let Some(s) = square(file + df, rank + dr) {
                let p = self.board[s as usize];
                if own(p) && kind(p) == KING {
                    return true;
                }
            }
        }
        for (dirs, slider) in [(ROOK_DIRS, ROOK), (BISHOP_DIRS, BISHOP)] {
            for (df, dr) in dirs {
                let (mut f, mut r) = (file + df, rank + dr);
                while let Some(s) = square(f, r) {
                    let p = self.board[s as usize];
                    if p != EMPTY {
                        if own(p) && (kind(p) == slider || kind(p) == QUEEN) {
                            return true;
                        }
                        break;
                    }
                    f += df;
                    r += dr;
                }
            }
        }
        false
    }

    pub fn in_check(&self) -> bool {
        self.king_square(self.white_to_move).is_some_and(|k| self.is_attacked(k, !self.white_to_move))
    }

    fn pseudo_moves(&self, list: &mut MoveList) {
        let white = self.white_to_move;
        for from in 0..64u8 {
            let piece = self.board[from as usize];
            if piece == EMPTY || is_white(piece) != white {
                continue;
            }
            let (file, rank) = (file_of(from), rank_of(from));
            match kind(piece) {
                PAWN => self.pawn_moves(from, list),
                KNIGHT => self.step_moves(from, &KNIGHT_STEPS, list),
                KING => {
                    self.step_moves(from, &KING_STEPS, list);
                    self.castling_moves(from, list);
                }
                slider => {
                    let dirs: &[(i8, i8)] = match slider {
                        ROOK => &ROOK_DIRS,
                        BISHOP => &BISHOP_DIRS,
                        _ => &KING_STEPS,
                    };
                    for &(df, dr) in dirs {
                        let (mut f, mut r) = (file + df, rank + dr);
                        while let Some(to) = square(f, r) {
                            let target = self.board[to as usize];
                            if target == EMPTY {
                                list.push(Move { from, to, promotion: 0 });
                            } else {
                                if is_white(target) != white {
                                    list.push(Move { from, to, promotion: 0 });
                                }
                                break;
                            }
                            f += df;
                            r += dr;
                        }
                    }
                }
            }
        }
    }

    fn step_moves(&self, from: u8, steps: &[(i8, i8); 8], list: &mut MoveList) {
        let white = self.white_to_move;
        for &(df, dr) in steps {
            if let Some(to) = square(file_of(from) + df, rank_of(from) + dr) {
                let target = self.board[to as usize];
                if target == EMPTY || is_white(target) != white {
                    list.push(Move { from, to, promotion: 0 });
                }
            }
        }
    }

    fn pawn_moves(&self, from: u8, list: &mut MoveList) {
        let white = self.white_to_move;
        let (file, rank) = (file_of(from), rank_of(from));
        let (forward, start_rank, last_rank) = if white { (1, 1, 7) } else { (-1, 6, 0) };
        let add = |to: u8, list: &mut MoveList| {
            if rank_of(to) == last_rank {
                for promotion in [QUEEN, ROOK, BISHOP, KNIGHT] {
                    list.push(Move { from, to, promotion });
                }
            } else {
                list.push(Move { from, to, promotion: 0 });
            }
        };
        if let Some(one) = square(file, rank + forward) {
            if self.board[one as usize] == EMPTY {
                add(one, list);
                if rank == start_rank {
                    if let Some(two) = square(file, rank + 2 * forward) {
                        if self.board[two as usize] == EMPTY {
                            add(two, list);
                        }
                    }
                }
            }
        }
        for df in [-1, 1] {
            if let Some(to) = square(file + df, rank + forward) {
                let target = self.board[to as usize];
                if (target != EMPTY && is_white(target) != white) || self.en_passant == Some(to) {
                    add(to, list);
                }
            }
        }
    }

    fn castling_moves(&self, from: u8, list: &mut MoveList) {
        let white = self.white_to_move;
        let (home, king_side, queen_side) = if white { (4u8, CASTLE_WK, CASTLE_WQ) } else { (60u8, CASTLE_BK, CASTLE_BQ) };
        if from != home || self.is_attacked(home, !white) {
            return;
        }
        let empty = |sq: u8| self.board[sq as usize] == EMPTY;
        let safe = |sq: u8| !self.is_attacked(sq, !white);
        if self.castling & king_side != 0 && empty(home + 1) && empty(home + 2) && safe(home + 1) && safe(home + 2) {
            list.push(Move { from, to: home + 2, promotion: 0 });
        }
        if self.castling & queen_side != 0
            && empty(home - 1)
            && empty(home - 2)
            && empty(home - 3)
            && safe(home - 1)
            && safe(home - 2)
        {
            list.push(Move { from, to: home - 2, promotion: 0 });
        }
    }

    /// The position after `m`, which must be at least pseudo-legal here.
    pub fn play(&self, m: Move) -> Position {
        let mut next = *self;
        let white = self.white_to_move;
        let piece = self.board[m.from as usize];
        let captured = self.board[m.to as usize];
        next.board[m.from as usize] = EMPTY;
        next.board[m.to as usize] = if m.promotion != 0 { m.promotion | (piece & BLACK) } else { piece };
        next.en_passant = None;

        if kind(piece) == PAWN {
            if self.en_passant == Some(m.to) {
                // The pawn taken en passant stands beside the taker, not on the square it lands on.
                let taken = if white { m.to - 8 } else { m.to + 8 };
                next.board[taken as usize] = EMPTY;
            }
            if m.to.abs_diff(m.from) == 16 {
                next.en_passant = Some((m.from + m.to) / 2);
            }
        }
        if kind(piece) == KING && m.to.abs_diff(m.from) == 2 {
            // Castling: the rook jumps over the king.
            let (rook_from, rook_to) = if m.to > m.from { (m.from + 3, m.from + 1) } else { (m.from - 4, m.from - 1) };
            next.board[rook_to as usize] = next.board[rook_from as usize];
            next.board[rook_from as usize] = EMPTY;
        }
        for sq in [m.from, m.to] {
            next.castling &= match sq {
                4 => !(CASTLE_WK | CASTLE_WQ),
                0 => !CASTLE_WQ,
                7 => !CASTLE_WK,
                60 => !(CASTLE_BK | CASTLE_BQ),
                56 => !CASTLE_BQ,
                63 => !CASTLE_BK,
                _ => !0,
            };
        }
        next.halfmove_clock = if kind(piece) == PAWN || captured != EMPTY { 0 } else { self.halfmove_clock + 1 };
        if !white {
            next.fullmove += 1;
        }
        next.white_to_move = !white;
        next
    }

    /// Every legal move of the side to move.
    pub fn legal_moves(&self) -> MoveList {
        let mut pseudo = MoveList::new();
        self.pseudo_moves(&mut pseudo);
        let mut legal = MoveList::new();
        let white = self.white_to_move;
        for &m in pseudo.as_slice() {
            let next = self.play(m);
            let safe = next.king_square(white).map_or(true, |k| !next.is_attacked(k, !white));
            if safe {
                legal.push(m);
            }
        }
        legal
    }

    /// Whether `m` captures something (en passant included).
    pub fn is_capture(&self, m: Move) -> bool {
        self.board[m.to as usize] != EMPTY
            || (kind(self.board[m.from as usize]) == PAWN && self.en_passant == Some(m.to))
    }

    /// How the game ended, if it has: by the rules that need no claim. Repetition is the caller's
    /// to count (see [`Position::key`]).
    pub fn outcome(&self) -> Option<Outcome> {
        if self.legal_moves().is_empty() {
            return Some(if self.in_check() { Outcome::Checkmate } else { Outcome::Stalemate });
        }
        if self.halfmove_clock >= 100 {
            return Some(Outcome::FiftyMoves);
        }
        if self.insufficient_material() {
            return Some(Outcome::InsufficientMaterial);
        }
        None
    }

    /// King against king, or with one knight or bishop on the board in all.
    fn insufficient_material(&self) -> bool {
        let mut minors = 0;
        for &piece in &self.board {
            match kind(piece) {
                0 | KING => {}
                KNIGHT | BISHOP => minors += 1,
                _ => return false,
            }
        }
        minors <= 1
    }

    /// A number that is the same for positions that count as repeated (same pieces, side to
    /// move, castling rights and en-passant square).
    pub fn key(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |b: u8| {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        };
        for &piece in &self.board {
            mix(piece);
        }
        mix(self.white_to_move as u8);
        mix(self.castling);
        mix(self.en_passant.map_or(255, |s| s));
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perft(p: &Position, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        let moves = p.legal_moves();
        if depth == 1 {
            return moves.len() as u64;
        }
        moves.as_slice().iter().map(|&m| perft(&p.play(m), depth - 1)).sum()
    }

    #[test]
    fn perft_from_the_start() {
        let p = Position::start();
        assert_eq!(perft(&p, 1), 20);
        assert_eq!(perft(&p, 2), 400);
        assert_eq!(perft(&p, 3), 8_902);
        assert_eq!(perft(&p, 4), 197_281);
    }

    #[test]
    fn perft_kiwipete_covers_castling_pins_and_en_passant() {
        let p = Position::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1").unwrap();
        assert_eq!(perft(&p, 1), 48);
        assert_eq!(perft(&p, 2), 2_039);
        assert_eq!(perft(&p, 3), 97_862);
    }

    #[test]
    fn perft_endgame_with_en_passant_pins() {
        let p = Position::from_fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1").unwrap();
        assert_eq!(perft(&p, 1), 14);
        assert_eq!(perft(&p, 2), 191);
        assert_eq!(perft(&p, 3), 2_812);
        assert_eq!(perft(&p, 4), 43_238);
    }

    #[test]
    fn perft_promotions() {
        let p = Position::from_fen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1").unwrap();
        assert_eq!(perft(&p, 1), 6);
        assert_eq!(perft(&p, 2), 264);
        assert_eq!(perft(&p, 3), 9_467);
    }

    #[test]
    fn perft_position_five() {
        let p = Position::from_fen("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8").unwrap();
        assert_eq!(perft(&p, 1), 44);
        assert_eq!(perft(&p, 2), 1_486);
        assert_eq!(perft(&p, 3), 62_379);
    }

    #[test]
    fn fen_round_trips() {
        for fen in [
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq e6 0 2",
            "8/8/8/8/8/5k2/8/5K2 b - - 99 120",
        ] {
            let p = Position::from_fen(fen).unwrap();
            let mut buf = [0u8; 96];
            let n = p.write_fen(&mut buf);
            assert_eq!(core::str::from_utf8(&buf[..n]).unwrap(), fen);
        }
        assert_eq!(Position::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").unwrap(), Position::start());
    }

    #[test]
    fn fools_mate_is_checkmate() {
        let mut p = Position::start();
        for uci in ["f2f3", "e7e5", "g2g4", "d8h4"] {
            let m = *p
                .legal_moves()
                .as_slice()
                .iter()
                .find(|m| {
                    let mut b = [0u8; 5];
                    let n = m.write_uci(&mut b);
                    &b[..n] == uci.as_bytes()
                })
                .unwrap();
            p = p.play(m);
        }
        assert_eq!(p.outcome(), Some(Outcome::Checkmate));
        assert!(p.white_to_move);
    }

    #[test]
    fn stalemate_and_bare_kings_are_draws() {
        let stalemate = Position::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
        assert_eq!(stalemate.outcome(), Some(Outcome::Stalemate));
        let bare = Position::from_fen("8/8/4k3/8/8/3K4/8/8 w - - 0 1").unwrap();
        assert_eq!(bare.outcome(), Some(Outcome::InsufficientMaterial));
        let knight = Position::from_fen("8/8/4k3/8/8/3KN3/8/8 w - - 0 1").unwrap();
        assert_eq!(knight.outcome(), Some(Outcome::InsufficientMaterial));
        let rook = Position::from_fen("8/8/4k3/8/8/3KR3/8/8 w - - 0 1").unwrap();
        assert_eq!(rook.outcome(), None);
    }
}
