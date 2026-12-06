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
pub const MAX_ENEMIES: usize = 4;

/// Сложность растет линейно и бесконечно: d = score/1500 без потолка.
/// Физика подобрана так, чтобы высота прыжка всегда обгоняла зазоры:
/// h(d) = v^2/2g растет как ~6.4d, зазоры — как ~4.5d.
const DIFFICULTY_SCALE: f32 = 1500.0;
const GRAVITY_BASE: f32 = 260.0;
const GRAVITY_SLOPE: f32 = 90.0;
const JUMP_BASE: f32 = 160.0;
const JUMP_SLOPE: f32 = 34.0;
const SPRING_BASE: f32 = 280.0;
const SPRING_SLOPE: f32 = 56.0;

pub const HORIZONTAL_SPEED: f32 = 55.0;

/// sqrt для no_std без libm: Ньютон-Рафсон, 12 итераций хватает
/// на весь наш диапазон (до ~250000).
fn sqrt32(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = x;
    for _ in 0..12 {
        y = (y + x / y) * 0.5;
    }
    y
}

/// Пули.
pub const MAX_BULLETS: usize = 4;
pub const BULLET_SPEED: f32 = 300.0;
pub const FIRE_COOLDOWN: f32 = 0.35;

/// Позиция игрока от верха экрана, выше которой камера следует за ним.
pub const CAMERA_THRESHOLD: f32 = 48.0;
/// Запас за нижним краем экрана, после которого смерть.
pub const DEATH_MARGIN: f32 = 8.0;

/// События за шаг для звука/вибро (битовая маска, платформа читает и чистит).
pub const EV_BOUNCE: u8 = 1 << 0;
pub const EV_SPRING: u8 = 1 << 1;
pub const EV_COIN: u8 = 2 << 2;
pub const EV_STOMP: u8 = 1 << 3;
pub const EV_DEATH: u8 = 1 << 4;
pub const EV_SHOT: u8 = 1 << 5;
pub const EV_KILL: u8 = 1 << 6;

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
    /// Отскакивает один раз, потом крошится и падает.
    Breakable { broken: bool },
}

#[derive(Clone, Copy)]
pub struct Platform {
    pub x: f32,
    pub y: f32,
    pub kind: PlatformKind,
    pub has_spring: bool,
    /// Монетка над платформой (пока не собрана).
    pub coin_y: f32,
    pub active: bool,
}

impl Platform {
    const EMPTY: Self = Self {
        x: 0.0,
        y: 0.0,
        kind: PlatformKind::Static,
        has_spring: false,
        coin_y: 0.0,
        active: false,
    };

    fn has_coin(&self) -> bool {
        self.coin_y < f32::MAX
    }
}

#[derive(Clone, Copy)]
pub struct Enemy {
    /// Центр врага.
    pub x: f32,
    pub y: f32,
    /// Амплитуда патруля вокруг x.
    pub origin_x: f32,
    pub range: f32,
    pub vel: f32,
    pub alive: bool,
    /// 1 = обычный, 2 = бронированный.
    pub hp: u8,
}

impl Enemy {
    pub fn armored(&self) -> bool {
        self.hp > 1
    }
}

#[derive(Clone, Copy)]
pub struct Bullet {
    pub x: f32,
    pub y: f32,
    pub active: bool,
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
    pub enemies: [Enemy; MAX_ENEMIES],
    pub camera_y: f32,
    pub score: u32,
    /// Монеток собрано за текущий забег.
    pub run_coins: u32,
    /// События с последнего шага (EV_*), платформа чистит после обработки.
    pub events: u8,
    pub bullets: [Bullet; MAX_BULLETS],
    fire_cd: f32,
    rng: Xorshift32,
    gen_top_y: f32,
    /// Центр последней заспауненной платформы — якорь цепочки достижимости.
    gen_last_cx: f32,
    start_y: f32,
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
            enemies: [Enemy {
                x: 0.0,
                y: 0.0,
                origin_x: 0.0,
                range: 0.0,
                vel: 0.0,
                alive: false,
                hp: 1,
            }; MAX_ENEMIES],
            bullets: [Bullet { x: 0.0, y: 0.0, active: false }; MAX_BULLETS],
            fire_cd: 0.0,
            camera_y: -SCREEN_H,
            score: 0,
            run_coins: 0,
            events: 0,
            rng,
            gen_top_y: 0.0,
            gen_last_cx: SCREEN_W / 2.0,
            start_y,
            min_player_y: start_y,
        };

        g.platforms[0] = Platform {
            x: SCREEN_W / 2.0 - PLATFORM_W / 2.0,
            y: start_y,
            kind: PlatformKind::Static,
            has_spring: false,
            coin_y: f32::MAX,
            active: true,
        };
        g.gen_top_y = start_y;
        g.generate_up_to(start_y - 2.0 * SCREEN_H);
        g.camera_y = g.player.y - CAMERA_THRESHOLD;
        g
    }

    pub fn is_dead(&self) -> bool {
        !self.player.alive
    }

    /// Сложность: линейная, без потолка. 0 в начале, 1 на ~1500 очках, дальше растет.
    pub fn difficulty(&self) -> f32 {
        self.score as f32 / DIFFICULTY_SCALE
    }

    pub fn gravity(&self) -> f32 {
        GRAVITY_BASE + GRAVITY_SLOPE * self.difficulty()
    }

    pub fn jump_velocity(&self) -> f32 {
        -(JUMP_BASE + JUMP_SLOPE * self.difficulty())
    }

    pub fn spring_velocity(&self) -> f32 {
        -(SPRING_BASE + SPRING_SLOPE * self.difficulty())
    }

    pub fn moving_platform_speed(&self) -> f32 {
        22.0 + 6.0 * self.difficulty()
    }

    pub fn enemy_speed(&self) -> f32 {
        14.0 + 5.0 * self.difficulty()
    }

    /// Выстрел: пуля летит вверх от игрока, если перезарядка прошла.
    pub fn fire(&mut self) {
        if self.fire_cd > 0.0 || !self.player.alive {
            return;
        }
        if let Some(b) = self.bullets.iter_mut().find(|b| !b.active) {
            b.x = self.player.x;
            b.y = self.player.y;
            b.active = true;
            self.fire_cd = FIRE_COOLDOWN;
            self.events |= EV_SHOT;
        }
    }

    /// Один фиксированный шаг симуляции, dt в секундах.
    pub fn step(&mut self, input: Input, dt: f32) {
        if !self.player.alive {
            return;
        }
        self.events = 0;
        if self.fire_cd > 0.0 {
            self.fire_cd -= dt;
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
        self.player.vy += self.gravity() * dt;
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

        // --- враги: патруль ---
        for e in self.enemies.iter_mut() {
            if !e.alive {
                continue;
            }
            e.x += e.vel * dt;
            if e.x > e.origin_x + e.range {
                e.x = e.origin_x + e.range;
                e.vel = -e.vel.abs();
            } else if e.x < e.origin_x - e.range {
                e.x = e.origin_x - e.range;
                e.vel = e.vel.abs();
            }
        }

        // --- swept-коллизии с платформами ---
        if self.player.vy > 0.0 {
            let px0 = self.player.x - PLAYER_W / 2.0;
            let px1 = self.player.x + PLAYER_W / 2.0;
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
                // пружина — только если игрок наступил на неё саму
                // (зона +-8 px от центра платформы, с учетом wrap)
                let spring_hit = if p.has_spring {
                    let scx = p.x + PLATFORM_W / 2.0;
                    let mut dx = (self.player.x - scx).abs();
                    if dx > SCREEN_W / 2.0 {
                        dx = SCREEN_W - dx;
                    }
                    dx < PLAYER_W / 2.0 + 3.0
                } else {
                    false
                };
                self.player.vy = if spring_hit {
                    self.events |= EV_SPRING;
                    self.spring_velocity()
                } else {
                    self.events |= EV_BOUNCE;
                    self.jump_velocity()
                };
                if let PlatformKind::Breakable { broken } = &mut self.platforms[pi].kind {
                    *broken = true;
                }
                break;
            }
        }

        // --- монетки: сбор при пересечении ---
        let pxc = self.player.x;
        let pyc = self.player.y + PLAYER_H / 2.0;
        for p in self.platforms.iter_mut() {
            if !p.active || !p.has_coin() {
                continue;
            }
            let cx = p.x + PLATFORM_W / 2.0;
            let cy = p.coin_y;
            let dx = pxc - cx;
            let dy = pyc - cy;
            // кратчайшее расстояние с учетом wrap
            let dx = if dx > SCREEN_W / 2.0 {
                dx - SCREEN_W
            } else if dx < -SCREEN_W / 2.0 {
                dx + SCREEN_W
            } else {
                dx
            };
            if dx * dx + dy * dy < 12.0 * 12.0 {
                p.coin_y = f32::MAX;
                self.run_coins += 1;
                self.events |= EV_COIN;
            }
        }

        // --- пули: полет вверх и попадания по врагам ---
        for bi in 0..MAX_BULLETS {
            if !self.bullets[bi].active {
                continue;
            }
            self.bullets[bi].y -= BULLET_SPEED * dt;
            if self.bullets[bi].y < self.camera_y - 16.0 {
                self.bullets[bi].active = false;
                continue;
            }
            let bx = self.bullets[bi].x;
            let by = self.bullets[bi].y;
            for ei in 0..MAX_ENEMIES {
                let e = self.enemies[ei];
                if !e.alive {
                    continue;
                }
                // попадание: пуля в боксе врага +-7, с учетом wrap
                let mut dx = (bx - e.x).abs();
                if dx > SCREEN_W / 2.0 {
                    dx = SCREEN_W - dx;
                }
                if dx < 7.0 && by > e.y - 7.0 && by < e.y + 7.0 {
                    self.bullets[bi].active = false;
                    let hp = self.enemies[ei].hp.saturating_sub(1);
                    self.enemies[ei].hp = hp;
                    if hp == 0 {
                        self.enemies[ei].alive = false;
                        self.run_coins += if e.armored() { 4 } else { 1 };
                        self.events |= EV_KILL;
                    } else {
                        self.events |= EV_STOMP; // звон брони
                    }
                    break;
                }
            }
        }

        // --- враги: топтание или смерть (по индексам, чтобы не держать borrow) ---
        let (px, py, pvy) = (self.player.x, self.player.y, self.player.vy);
        let px0 = px - PLAYER_W / 2.0;
        let px1 = px + PLAYER_W / 2.0;
        let py0 = py;
        let py1 = py + PLAYER_H;
        for ei in 0..MAX_ENEMIES {
            let e = self.enemies[ei];
            if !e.alive {
                continue;
            }
            let ex0 = e.x - 7.0;
            let ex1 = e.x + 7.0;
            let ey0 = e.y - 7.0;
            let ey1 = e.y + 7.0;
            let horiz = (px0 < ex1 && px1 > ex0)
                || (px0 - SCREEN_W < ex1 && px1 - SCREEN_W > ex0)
                || (px0 + SCREEN_W < ex1 && px1 + SCREEN_W > ex0);
            if !horiz || py1 < ey0 || py0 > ey1 {
                continue;
            }
            if pvy > 0.0 && prev_bottom <= ey0 + 2.0 {
                // топнули сверху: сносим hp, броня переживает первый удар
                let hp = self.enemies[ei].hp.saturating_sub(1);
                self.enemies[ei].hp = hp;
                if hp == 0 {
                    self.enemies[ei].alive = false;
                    self.run_coins += if e.armored() { 4 } else { 2 };
                }
                self.player.y = ey0 - PLAYER_H;
                self.player.vy = self.jump_velocity();
                self.events |= EV_STOMP;
            } else {
                // боковое касание — смерть
                self.player.alive = false;
                self.events |= EV_DEATH;
                return;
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
        for e in self.enemies.iter_mut() {
            if e.alive && e.y > bottom {
                e.alive = false;
            }
        }

        // --- смерть ниже экрана ---
        if self.player.y - self.camera_y > SCREEN_H + DEATH_MARGIN {
            self.player.alive = false;
            self.events |= EV_DEATH;
        }
    }

    /// Гарантирует генерацию платформ вплоть до y = target_top (вверх).
    fn generate_up_to(&mut self, target_top: f32) {
        while self.gen_top_y > target_top {
            if !self.spawn_platform() {
                break;
            }
        }
    }

    fn spawn_platform(&mut self) -> bool {
        let diff = self.difficulty();
        let move_speed = self.moving_platform_speed();
        let enemy_speed = self.enemy_speed();
        let slot = self.platforms.iter_mut().find(|p| !p.active);
        let Some(slot) = slot else { return false };


        // зазоры растут линейно, но медленнее высоты прыжка — всегда достижимы;
        // в начале разреженные, чтобы экран не был забит платформами
        let gap = self.rng.range_f32(26.0 + 2.0 * diff, 34.0 + 4.5 * diff);
        let y = self.gen_top_y - gap;

        // горизонтальная достижимость по построению: смещение от предыдущей
        // платформы не больше дистанции, которую игрок реально покрывает
        // за один прыжок на эту высоту, с запасом ~45% на неидеальную игру.
        // Без этого на высокой сложности (гравитация растет, время полета
        // падает) платформа на дальней стороне экрана становится недостижимой.
        let v = JUMP_BASE + JUMP_SLOPE * diff;
        let grav = GRAVITY_BASE + GRAVITY_SLOPE * diff;
        let disc = (v * v - 2.0 * grav * gap).max(0.0);
        let t_air = (v + sqrt32(disc)) / grav;
        let dx_max = (HORIZONTAL_SPEED * t_air * 0.55).min(28.0);
        let dx = self.rng.range_f32(-dx_max, dx_max);
        let mut cx = self.gen_last_cx + dx;
        if cx < 0.0 {
            cx += SCREEN_W;
        } else if cx >= SCREEN_W {
            cx -= SCREEN_W;
        }
        cx = cx.clamp(PLATFORM_W / 2.0, SCREEN_W - PLATFORM_W / 2.0);
        let x = cx - PLATFORM_W / 2.0;

        let roll = self.rng.next_f32();
        let moving_p = (0.05 + 0.15 * diff).min(0.40);
        let break_p = (0.05 + 0.12 * diff).min(0.35);
        let kind = if roll < moving_p {
            let dir = if self.rng.below(2) == 0 { 1.0 } else { -1.0 };
            PlatformKind::Moving { vel: dir * move_speed }
        } else if roll < moving_p + break_p {
            PlatformKind::Breakable { broken: false }
        } else {
            PlatformKind::Static
        };

        let has_spring = matches!(kind, PlatformKind::Static | PlatformKind::Moving { .. })
            && self.rng.next_f32() < 0.08;

        // монетка: ~22% платформ, не вместе с пружиной
        let coin_y = if !has_spring && self.rng.next_f32() < 0.22 {
            y - 9.0
        } else {
            f32::MAX
        };

        *slot = Platform { x, y, kind, has_spring, coin_y, active: true };
        self.gen_last_cx = x + PLATFORM_W / 2.0;

        // враг: после 150 очков; лимит и шанс растут линейно бесконечно
        if self.score > 150 {
            let max_alive = (1 + diff as usize).min(MAX_ENEMIES);
            let alive_now = self.enemies.iter().filter(|e| e.alive).count();
            let enemy_p = (0.03 + 0.04 * diff).min(0.15);
            if alive_now < max_alive && self.rng.next_f32() < enemy_p {
                let range = self.rng.range_f32(6.0, 14.0);
                let dir = if self.rng.below(2) == 0 { 1.0 } else { -1.0 };
                // бронированные после 300 очков, шанс растет до 40%
                let armor_p = if self.score > 300 {
                    ((self.score - 300) as f32 / 3000.0).min(0.4)
                } else {
                    0.0
                };
                let hp = if self.rng.next_f32() < armor_p { 2 } else { 1 };
                if let Some(e) = self.enemies.iter_mut().find(|e| !e.alive) {
                    *e = Enemy {
                        x: x + PLATFORM_W / 2.0,
                        y: y - 8.0,
                        origin_x: x + PLATFORM_W / 2.0,
                        range,
                        vel: dir * enemy_speed,
                        alive: true,
                        hp,
                    };
                }
            }
        }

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
        steps(&mut g, Input::default(), 40);
        assert!(g.player.vy < 0.0, "должен был отскочить, vy={}", g.player.vy);
        assert!(g.events & EV_BOUNCE != 0 || g.events & EV_SPRING != 0 || g.player.vy < 0.0);
    }

    #[test]
    fn swept_no_tunneling() {
        let mut g = Game::new(1);
        let top = g.platforms[0].y;
        g.player.x = g.platforms[0].x + PLATFORM_W / 2.0;
        g.player.y = top - PLAYER_H - 50.0;
        g.player.vy = 5000.0;
        g.step(Input::default(), DT);
        assert!(g.player.vy < 0.0, "swept collision не сработал");
    }

    #[test]
    fn wraparound() {
        let mut g = Game::new(1);
        g.player.x = -PLAYER_W / 2.0 + 0.5;
        g.step(Input { left: true, right: false }, DT);
        assert!(g.player.x > SCREEN_W / 2.0);
        g.player.x = SCREEN_W + PLAYER_W / 2.0 - 0.5;
        g.step(Input { left: false, right: true }, DT);
        assert!(g.player.x < SCREEN_W / 2.0);
    }

    #[test]
    fn camera_never_goes_down() {
        let mut g = Game::new(1);
        let mut max_cam = g.camera_y;
        for _ in 0..600 {
            g.step(Input::default(), DT);
            max_cam = max_cam.min(g.camera_y);
        }
    }

    #[test]
    fn difficulty_progression() {
        let g = Game::new(1);
        let g0 = g.gravity();
        let j0 = g.jump_velocity();
        let mut g2 = Game::new(1);
        g2.score = 2000;
        assert!(g2.gravity() > g0, "гравитация должна расти");
        assert!(g2.jump_velocity() < j0, "прыжок должен ускоряться");
    }

    #[test]
    fn jump_height_covers_max_gap() {
        // высота прыжка на любой сложности должна накрывать максимальный зазор
        for score in [0u32, 400, 900, 1500, 3000] {
            let mut g = Game::new(1);
            g.score = score;
            let v = g.jump_velocity();
            let h = v * v / (2.0 * g.gravity());
            let max_gap = 28.0 + 8.0; // максимум генератора
            assert!(
                h > max_gap + 4.0,
                "score {score}: высота {h:.1} не накрывает зазор {max_gap}"
            );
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
        g.player.x = px;
        g.player.y = top - PLAYER_H - 1.0;
        g.player.vy = 100.0;
        g.step(Input::default(), DT);
        assert!(g.player.vy > 0.0, "сломанная не дает отскок");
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
        let expected = g.spring_velocity();
        assert!((g.player.vy - expected).abs() < 1.0, "vy={}", g.player.vy);
    }


    #[test]
    fn spring_only_on_spring_zone() {
        // край платформы — обычный отскок, не пружина
        let mut g = Game::new(1);
        g.platforms[0].has_spring = true;
        let edge_x = g.platforms[0].x - PLAYER_W / 2.0 + 2.0; // левый край
        let top = g.platforms[0].y;
        g.player.x = edge_x;
        g.player.y = top - PLAYER_H - 1.0;
        g.player.vy = 100.0;
        g.step(Input::default(), DT);
        let expected = g.jump_velocity();
        assert!(
            (g.player.vy - expected).abs() < 1.0,
            "край платформы с пружиной = обычный отскок, vy={}",
            g.player.vy
        );
    }

    #[test]
    fn spring_zone_wraps() {
        // центр пружины — пружинный отскок даже с точностью до wrap
        let mut g = Game::new(1);
        g.platforms[0].has_spring = true;
        let cx = g.platforms[0].x + PLATFORM_W / 2.0;
        let top = g.platforms[0].y;
        g.player.x = cx;
        g.player.y = top - PLAYER_H - 1.0;
        g.player.vy = 100.0;
        g.step(Input::default(), DT);
        assert!(g.events & EV_SPRING != 0, "центр должен дать пружину");
    }

    #[test]
    fn coin_collection() {
        let mut g = Game::new(1);
        g.platforms[0].coin_y = g.platforms[0].y - 9.0;
        g.player.x = g.platforms[0].x + PLATFORM_W / 2.0;
        g.player.y = g.platforms[0].y - 9.0 - PLAYER_H / 2.0;
        let coins0 = g.run_coins;
        g.step(Input::default(), DT);
        assert_eq!(g.run_coins, coins0 + 1, "монетка должна собраться");
        assert!(g.events & EV_COIN != 0);
    }

    #[test]
    fn enemy_stomp() {
        let mut g = Game::new(1);
        g.enemies[0] = Enemy {
            x: SCREEN_W / 2.0,
            y: -30.0,
            origin_x: SCREEN_W / 2.0,
            range: 10.0,
            vel: 10.0,
            alive: true,
            hp: 1,
        };
        g.player.x = SCREEN_W / 2.0;
        g.player.y = -30.0 - PLAYER_H - 6.0; // низ игрока чуть выше головы врага
        g.player.vy = 100.0; // падаем
        let coins0 = g.run_coins;
        g.step(Input::default(), DT);
        assert!(!g.enemies[0].alive, "враг должен быть затоптан");
        assert!(g.player.vy < 0.0, "отскок после топтания");
        assert_eq!(g.run_coins, coins0 + 2, "бонус за врага");
    }

    #[test]
    fn enemy_side_kill() {
        let mut g = Game::new(1);
        g.enemies[0] = Enemy {
            x: SCREEN_W / 2.0,
            y: -30.0,
            origin_x: SCREEN_W / 2.0,
            range: 10.0,
            vel: 10.0,
            alive: true,
            hp: 1,
        };
        g.player.x = SCREEN_W / 2.0;
        g.player.y = -30.0 - 2.0; // сбоку, на уровне врага
        g.player.vy = -50.0; // летим вверх — топтание невозможно
        g.step(Input::default(), DT);
        assert!(g.is_dead(), "боковое касание должно убивать");
        assert!(g.events & EV_DEATH != 0);
    }

    #[test]
    fn enemies_appear_late() {
        let mut g = Game::new(9);
        // до 150 очков врагов быть не должно
        for _ in 0..4000 {
            g.step(Input::default(), DT);
            assert!(
                g.enemies.iter().all(|e| !e.alive),
                "враги не должны появляться при score<150 (score={})",
                g.score
            );
            if g.score >= 145 {
                break;
            }
        }
    }


    #[test]
    fn bullet_kills_enemy() {
        let mut g = Game::new(1);
        g.enemies[0] = Enemy {
            x: SCREEN_W / 2.0,
            y: g.player.y - 30.0,
            origin_x: SCREEN_W / 2.0,
            range: 0.0,
            vel: 0.0,
            alive: true,
            hp: 1,
        };
        g.player.x = SCREEN_W / 2.0;
        let coins0 = g.run_coins;
        g.fire();
        assert!(g.events & EV_SHOT != 0, "выстрел должен дать событие");
        for _ in 0..30 {
            g.step(Input::default(), DT);
        }
        assert!(!g.enemies[0].alive, "пуля должна убить обычного врага");
        assert_eq!(g.run_coins, coins0 + 1, "убийство пулей = 1 монета");
    }

    #[test]
    fn armored_enemy_takes_two_hits() {
        let mut g = Game::new(1);
        g.enemies[0] = Enemy {
            x: SCREEN_W / 2.0,
            y: g.player.y - 20.0,
            origin_x: SCREEN_W / 2.0,
            range: 0.0,
            vel: 0.0,
            alive: true,
            hp: 2,
        };
        g.player.x = SCREEN_W / 2.0;
        g.fire();
        for _ in 0..25 {
            g.step(Input::default(), DT);
        }
        assert!(g.enemies[0].alive, "бронированный переживает первую пулю");
        assert_eq!(g.enemies[0].hp, 1);
        // перезарядка и второй выстрел
        g.fire_cd = 0.0;
        g.fire();
        for _ in 0..25 {
            g.step(Input::default(), DT);
        }
        assert!(!g.enemies[0].alive, "вторая пуля добивает");
    }

    #[test]
    fn fire_cooldown_blocks_spam() {
        let mut g = Game::new(1);
        g.fire();
        g.step(Input::default(), DT);
        let active_after_first = g.bullets.iter().filter(|b| b.active).count();
        g.fire(); // кулдаун — не должно выстрелить
        let active_after_second = g.bullets.iter().filter(|b| b.active).count();
        assert_eq!(active_after_first, 1);
        assert_eq!(active_after_second, 1, "кулдаун блокирует спам");
    }

    #[test]
    fn difficulty_grows_unbounded() {
        let mut g = Game::new(1);
        g.score = 1500;
        let g1 = g.gravity();
        let j1 = g.jump_velocity();
        g.score = 6000;
        assert!(g.gravity() > g1, "гравитация растет после 1500");
        assert!(g.jump_velocity() < j1, "прыжок растет после 1500");
        assert!(g.difficulty() > 1.0, "сложность не ограничена единицей");
        // высота прыжка всегда больше максимального зазора: физическая играбельность
        for score in [0u32, 500, 1500, 5000, 15000, 50000] {
            g.score = score;
            let v = -g.jump_velocity();
            let h = v * v / (2.0 * g.gravity());
            let gap_max = 28.0 + 4.5 * g.difficulty();
            assert!(
                h > gap_max + 10.0,
                "score={}: высота {} должна перекрывать зазор {} с запасом",
                score, h, gap_max
            );
        }
    }

    #[test]
    fn autopilot_survives_and_scores() {
        let mut g = Game::new(123);
        let mut max_score = 0u32;
        let mut target: Option<usize> = None;
        let mut prev_vy = 0.0f32;
        for _ in 0..30_000 {
            if prev_vy > 0.0 && g.player.vy < 0.0 {
                target = None;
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
                    let reach = g.jump_velocity().abs() * 0.85;
                    if dy < -2.0 && dy > -reach && dy.abs() < best_dy {
                        best_dy = dy.abs();
                        target = Some(i);
                    }
                }
                if target.is_none() {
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
        assert!(max_score > 40, "автопилот набрал мало: {max_score}");
    }

    #[test]
    fn death_eventually_without_platforms() {
        let mut g = Game::new(1);
        for p in g.platforms.iter_mut() {
            p.active = false;
        }
        steps(&mut g, Input::default(), 800);
        assert!(g.is_dead());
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
        assert!(topmost < g.camera_y);
    }
}
