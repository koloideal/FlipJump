
#![cfg_attr(not(test), no_std)]

mod rng;
pub mod game;

pub use game::{Enemy, Game, Input, Platform, PlatformKind, Player,
               EV_BOUNCE, EV_COIN, EV_DEATH, EV_KILL, EV_SHOT, EV_SPRING, EV_STOMP};
pub use rng::Xorshift32;

pub const SCREEN_W: f32 = 64.0;

pub const SCREEN_H: f32 = 128.0;
