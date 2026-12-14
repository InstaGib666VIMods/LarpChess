//! LarpChess without the game: the rules of chess, a small built-in opponent, a game as the
//! player drives it, and the pictures the board is made of. Nothing here touches GTA, so it is
//! tested on its own (`cargo test`).

#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod ai;
pub mod chess;
#[cfg(windows)]
pub mod engine;
pub mod game;
pub mod layout;
pub mod nerve;
pub mod render;
pub mod uci;
