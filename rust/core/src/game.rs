//! Игровая логика flipjump.
//!
//! Мир в мировых координатах: y уменьшается вверх бесконечно.
//! Камера движется только вверх за игроком. Отрисовка: screen_y = world_y - camera_y.

use crate::rng::Xorshift32;
use crate::{SCREEN_H, SCREEN_W};

pub const PLAYER_W: f32 = 10.0;
pub const PLAYER_H: f32 = 10.0;
pub const PLATFORM_W: f32 = 20.0;
pub const PLATFORM_H: f32 = 4.0;
pub const MAX_PLATFORMS: usize = 16;

pub const GRAVITY: f32 = 400.0;
pub const JUMP_VELOCITY: f32 = -195.0;
pub const SPRING_VELOCITY: f32 = -310.0;
pub const HORIZONTAL_SPEED: f32 = 55.0;
pub const MOVING_PLATFORM_SPEED: f32 = 22.0;

/// Позиция игрока от верха экрана, выше которой камера следует за ним.
pub const CAMERA_THRESHOLD: f32 = 48.0;
/// Запас за нижним краем экрана, после которого смерть.
pub const DEATH_MARGIN: f32 = 8.0;

#[derive(Clone, Copy, Default)]
pub struct Input {
    pub left: bool,
    pub right: bool,
}

impl Input {
    fn axis(&self) -> f32 {
        match (self.left, self.right) {
            (true, false) => -1.0,
            (false, true) => 1.0,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PlatformKind {
    Static,
    /// Патрулирует горизонтально в пределах экрана, vel меняет знак у краев.
    Moving { vel: f32 },
    /// Ломается при касании, отскока не дает.
    Breakable { broken: bool },
}

#[derive(Clone, Copy)]
pub struct Platform {
    pub x: f32,
    pub y: f32,
    pub kind: PlatformKind,
    pub has_spring: bool,
    pub active: bool,
}

impl Platform {
    const EMPTY: Self = Self {
        x: 0.0,
        y: 0.0,
        kind: PlatformKind::Static,
        has_spring: false,
        active: false,
    };
}

pub struct Player {
    /// Центр игрока.
    pub x: f32,
    /// Верх игрока.
    pub y: f32,
    pub vy: f32,
    pub alive: bool,
}

pub struct Game {
    pub player: Player,
    pub platforms: [Platform; MAX_PLATFORMS],
    pub camera_y: f32,
    pub score: u32,
    rng: Xorshift32,
    /// Самая высокая (минимальная y) сгенерированная платформа.
    gen_top_y: f32,
    /// Стартовая y игрока — точка отсчета счета.
    start_y: f32,
    /// Минимальная достигнутая высота игрока (наименьший y).
    min_player_y: f32,
}

impl Game {
    pub fn new(seed: u32) -> Self {
        let mut rng = Xorshift32::new(seed);
        let start_y = 0.0;
        let mut g = Game {
            player: Player {
                x: SCREEN_W / 2.0,
                y: start_y - 40.0,
                vy: 0.0,
                alive: true,
            },
            platforms: [Platform::EMPTY; MAX_PLATFORMS],
            camera_y: -SCREEN_H,
            score: 0,
            rng,
            gen_top_y: 0.0,
            start_y,
            min_player_y: start_y,
        };

        // Стартовая платформа ровно под игроком.
        g.platforms[0] = Platform {
            x: SCREEN_W / 2.0 - PLATFORM_W / 2.0,
            y: start_y,
            kind: PlatformKind::Static,
            has_spring: false,
            active: true,
        };
        g.gen_top_y = start_y;
        // Начальная генерация на пару экранов вверх.
        g.generate_up_to(start_y - 2.0 * SCREEN_H);
        g.camera_y = g.player.y - CAMERA_THRESHOLD;
        g
    }

    pub fn is_dead(&self) -> bool {
        !self.player.alive
    }

    /// Один фиксированный шаг симуляции, dt в секундах.
    pub fn step(&mut self, input: Input, dt: f32) {
        if !self.player.alive {
            return;
        }

        // --- горизонтальное движение с wrap-around ---
        self.player.x += input.axis() * HORIZONTAL_SPEED * dt;
        let half = PLAYER_W / 2.0;
        let span = SCREEN_W + PLAYER_W; // от -half до SCREEN_W+half
        if self.player.x < -half {
            self.player.x += span;
        } else if self.player.x > SCREEN_W + half {
            self.player.x -= span;
        }

        // --- вертикальная физика ---
        let prev_bottom = self.player.y + PLAYER_H;
        self.player.vy += GRAVITY * dt;
        self.player.y += self.player.vy * dt;
        let new_bottom = self.player.y + PLAYER_H;

        // --- движение платформ ---
        for p in self.platforms.iter_mut() {
            if !p.active {
                continue;
            }
            if matches!(p.kind, PlatformKind::Breakable { broken: true }) {
                p.y += 220.0 * dt; // сломанная падает
                if p.y > self.camera_y + SCREEN_H + 20.0 {
                    p.active = false;
                }
            }
            if let PlatformKind::Moving { vel } = &mut p.kind {
                p.x += *vel * dt;
                if p.x <= 0.0 {
                    p.x = 0.0;
                    *vel = vel.abs();
                } else if p.x >= SCREEN_W - PLATFORM_W {
                    p.x = SCREEN_W - PLATFORM_W;
                    *vel = -vel.abs();
                }
            }
        }

        // --- swept-коллизии: пересечение верха платформы за кадр ---
        if self.player.vy > 0.0 {
            let px0 = self.player.x - PLAYER_W / 2.0;
            let px1 = self.player.x + PLAYER_W / 2.0;
            // учет wrap: проверяем также сдвинутую на ширину экрана копию
            let mut bounced = false;
            for pi in 0..MAX_PLATFORMS {
                let p = self.platforms[pi];
                if !p.active || matches!(p.kind, PlatformKind::Breakable { broken: true }) {
                    continue;
                }
                let top = p.y;
                if !(prev_bottom <= top && new_bottom >= top) {
                    continue;
                }
                let horiz = (px0 < p.x + PLATFORM_W && px1 > p.x)
                    || (px0 - SCREEN_W < p.x + PLATFORM_W && px1 - SCREEN_W > p.x)
                    || (px0 + SCREEN_W < p.x + PLATFORM_W && px1 + SCREEN_W > p.x);
                if !horiz {
                    continue;
                }
                // отскок есть всегда; ломающаяся при этом трескается
                self.player.y = top - PLAYER_H;
                self.player.vy = if p.has_spring { SPRING_VELOCITY } else { JUMP_VELOCITY };
                if let PlatformKind::Breakable { broken } = &mut self.platforms[pi].kind {
                    *broken = true;
                }
                bounced = true;
                if bounced {
                    break;
                }
            }
        }

        // --- камера только вверх ---
        let target = self.player.y - CAMERA_THRESHOLD;
        if target < self.camera_y {
            self.camera_y = target;
        }

        // --- счет по максимальной высоте ---
        if self.player.y < self.min_player_y {
            self.min_player_y = self.player.y;
        }
        let h = self.start_y - self.min_player_y;
        if h > 0.0 {
            self.score = (h / 10.0) as u32;
        }

        // --- генерация и сборка мусора ---
        self.generate_up_to(self.camera_y - SCREEN_H);
        let bottom = self.camera_y + SCREEN_H + DEATH_MARGIN * 2.0;
        for p in self.platforms.iter_mut() {
            if p.active && p.y > bottom {
                p.active = false;
            }
        }

        // --- смерть ниже экрана ---
        if self.player.y - self.camera_y > SCREEN_H + DEATH_MARGIN {
            self.player.alive = false;
        }
    }

    /// Гарантирует генерацию платформ вплоть до y = target_top (вверх).
    fn generate_up_to(&mut self, target_top: f32) {
        while self.gen_top_y > target_top {
            if !self.spawn_platform() {
                break; // нет свободных слотов
            }
        }
    }

    fn spawn_platform(&mut self) -> bool {
        let slot = self.platforms.iter_mut().find(|p| !p.active);
        let Some(slot) = slot else { return false };

        // сложность: 0..1 на протяжении первых ~2000 очков
        let diff = (self.score as f32 / 2000.0).min(1.0);

        let gap = self.rng.range_f32(22.0, 30.0 + 8.0 * diff);
        let y = self.gen_top_y - gap;
        let x = self.rng.range_f32(0.0, SCREEN_W - PLATFORM_W);

        let roll = self.rng.next_f32();
        let moving_p = 0.05 + 0.25 * diff;
        let break_p = 0.05 + 0.20 * diff;
        let kind = if roll < moving_p {
            let dir = if self.rng.below(2) == 0 { 1.0 } else { -1.0 };
            PlatformKind::Moving { vel: dir * MOVING_PLATFORM_SPEED }
        } else if roll < moving_p + break_p {
            PlatformKind::Breakable { broken: false }
        } else {
            PlatformKind::Static
        };

        let spring_p = 0.08;
        let has_spring = matches!(kind, PlatformKind::Static | PlatformKind::Moving { .. })
            && self.rng.next_f32() < spring_p;

        *slot = Platform { x, y, kind, has_spring, active: true };
        self.gen_top_y = y;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn steps(g: &mut Game, input: Input, n: usize) {
        for _ in 0..n {
            g.step(input, DT);
        }
    }

    #[test]
    fn initial_state() {
        let g = Game::new(1);
        assert!(g.player.alive);
        assert!(g.platforms[0].active);
        assert!(g.platforms.iter().filter(|p| p.active).count() > 3);
    }

    #[test]
    fn determinism() {
        let a = Game::new(42);
        let b = Game::new(42);
        for (pa, pb) in a.platforms.iter().zip(b.platforms.iter()) {
            assert_eq!(pa.x.to_bits(), pb.x.to_bits());
            assert_eq!(pa.y.to_bits(), pb.y.to_bits());
        }
    }

    #[test]
    fn first_bounce_happens() {
        let mut g = Game::new(1);
        // игрок стартует над стартовой платформой и падает на нее
        steps(&mut g, Input::default(), 30);
        assert!(g.player.vy < 0.0, "должен был отскочить вверх, vy={}", g.player.vy);
    }

    #[test]
    fn swept_no_tunneling() {
        // экстремально большая скорость падения — платформа все равно ловит
        let mut g = Game::new(1);
        let top = g.platforms[0].y;
        g.player.x = g.platforms[0].x + PLATFORM_W / 2.0;
        g.player.y = top - PLAYER_H - 50.0;
        g.player.vy = 5000.0; // ~83 px за кадр
        g.step(Input::default(), DT);
        assert!(g.player.vy < 0.0, "swept collision не сработал");
    }

    #[test]
    fn wraparound() {
        let mut g = Game::new(1);
        g.player.x = -PLAYER_W / 2.0 + 0.5;
        g.step(Input { left: true, right: false }, DT);
        assert!(g.player.x > SCREEN_W / 2.0, "должен уйти направо, x={}", g.player.x);
        g.player.x = SCREEN_W + PLAYER_W / 2.0 - 0.5;
        g.step(Input { left: false, right: true }, DT);
        assert!(g.player.x < SCREEN_W / 2.0, "должен уйти налево, x={}", g.player.x);
    }

    #[test]
    fn camera_never_goes_down() {
        let mut g = Game::new(1);
        let mut max_cam = g.camera_y;
        for _ in 0..600 {
            g.step(Input::default(), DT);
            assert!(g.camera_y <= max_cam + f32::EPSILON || g.camera_y < max_cam);
            max_cam = max_cam.min(g.camera_y);
        }
    }

    #[test]
    fn breakable_bounces_once_then_breaks() {
        let mut g = Game::new(1);
        g.platforms[0].kind = PlatformKind::Breakable { broken: false };
        let px = g.platforms[0].x + PLATFORM_W / 2.0;
        let top = g.platforms[0].y;
        g.player.x = px;
        g.player.y = top - PLAYER_H - 1.0;
        g.player.vy = 100.0;
        g.step(Input::default(), DT);
        assert!(g.player.vy < 0.0, "первый контакт должен дать отскок");
        assert!(matches!(g.platforms[0].kind, PlatformKind::Breakable { broken: true }));
        assert!(g.platforms[0].active, "остается видимой пока падает");
        // повторного отскока нет: платформа больше не коллидирует
        g.player.x = px;
        g.player.y = top - PLAYER_H - 1.0;
        g.player.vy = 100.0;
        let vy_before = g.player.vy;
        g.step(Input::default(), DT);
        assert!(g.player.vy > 0.0, "сломанная не дает отскок, before={vy_before}");
    }

    #[test]
    fn spring_boosts() {
        let mut g = Game::new(1);
        g.platforms[0].has_spring = true;
        let px = g.platforms[0].x + PLATFORM_W / 2.0;
        let top = g.platforms[0].y;
        g.player.x = px;
        g.player.y = top - PLAYER_H - 1.0;
        g.player.vy = 100.0;
        g.step(Input::default(), DT);
        assert!((g.player.vy - SPRING_VELOCITY).abs() < 1.0, "vy={}", g.player.vy);
    }

    /// Бот с фиксацией цели: при отскоке (смена знака vy) выбирает платформу
    /// выше и целится в нее до посадки или промаха. Проверяет, что игра
    /// в принципе проходима: бот прогрессирует и не умирает мгновенно.
    #[test]
    fn autopilot_survives_and_scores() {
        let mut g = Game::new(123);
        let mut max_score = 0u32;
        let mut target: Option<usize> = None;
        let mut prev_vy = 0.0f32;
        for _ in 0..20_000 {
            if prev_vy > 0.0 && g.player.vy < 0.0 {
                target = None; // отскочили — цель достигнута, нужна новая
            }
            prev_vy = g.player.vy;
            if let Some(ti) = target {
                let tp = g.platforms[ti];
                if !tp.active
                    || matches!(tp.kind, PlatformKind::Breakable { .. })
                    || g.player.y - tp.y > 15.0
                {
                    target = None;
                }
            }
            if target.is_none() {
                let mut best_dy = f32::MAX;
                for (i, pl) in g.platforms.iter().enumerate() {
                    if !pl.active || matches!(pl.kind, PlatformKind::Breakable { .. }) {
                        continue;
                    }
                    let dy = pl.y - g.player.y;
                    // цель выше игрока в пределах досягаемости прыжка (с учетом PLAYER_H)
                    if dy < -2.0 && dy > -48.0 && dy.abs() < best_dy {
                        best_dy = dy.abs();
                        target = Some(i);
                    }
                }
                if target.is_none() {
                    // восстановление: ближайшая платформа ниже
                    let mut bd = f32::MAX;
                    for (i, pl) in g.platforms.iter().enumerate() {
                        if !pl.active || matches!(pl.kind, PlatformKind::Breakable { .. }) {
                            continue;
                        }
                        let dy = pl.y - g.player.y;
                        if dy > 0.0 && dy < bd {
                            bd = dy;
                            target = Some(i);
                        }
                    }
                }
            }
            let input = if let Some(i) = target {
                let pl = g.platforms[i];
                let t = pl.x + PLATFORM_W / 2.0;
                let mut dx = t - g.player.x;
                if dx > SCREEN_W / 2.0 {
                    dx -= SCREEN_W;
                } else if dx < -SCREEN_W / 2.0 {
                    dx += SCREEN_W;
                }
                Input { left: dx < -1.0, right: dx > 1.0 }
            } else {
                Input::default()
            };
            g.step(input, DT);
            max_score = max_score.max(g.score);
            if g.is_dead() {
                break;
            }
        }
        assert!(max_score > 30, "автопилот не прогрессирует: {max_score}, dead={}", g.is_dead());
    }

    #[test]
    fn trace_dump() {
        // компактная регрессия: просто прогон без паник
        let mut g = Game::new(7);
        for _ in 0..600 {
            g.step(Input::default(), DT);
        }
    }

    #[test]
    fn death_eventually_without_platforms() {
        let mut g = Game::new(1);
        for p in g.platforms.iter_mut() {
            p.active = false;
        }
        steps(&mut g, Input::default(), 600);
        assert!(g.is_dead(), "без платформ должен умереть");
    }

    #[test]
    fn generation_keeps_ahead() {
        let mut g = Game::new(7);
        steps(&mut g, Input::default(), 1200);
        let topmost = g
            .platforms
            .iter()
            .filter(|p| p.active)
            .map(|p| p.y)
            .fold(f32::INFINITY, f32::min);
        // всегда есть платформа выше камеры минимум на экран вперед
        assert!(topmost < g.camera_y, "генерация отстает: top={topmost} cam={}", g.camera_y);
    }

}
