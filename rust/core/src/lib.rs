//! Игровое ядро flipjump — чистая логика без привязки к платформе.
//! no_std для железа, std для хостовых тестов.
//!
//! Система координат: логический портретный экран 64x128, y вниз.
//! Игрок прыгает вверх, мир скроллится вниз. Края экрана wrap-around.

#![cfg_attr(not(test), no_std)]

mod rng;
pub mod game;

pub use game::{Enemy, Game, Input, Platform, PlatformKind, Player,
               EV_BOUNCE, EV_COIN, EV_DEATH, EV_KILL, EV_SHOT, EV_SPRING, EV_STOMP};
pub use rng::Xorshift32;

/// Логическая ширина экрана в портретной ориентации.
pub const SCREEN_W: f32 = 64.0;
/// Логическая высота экрана в портретной ориентации.
pub const SCREEN_H: f32 = 128.0;
