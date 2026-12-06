//! flipjump — Doodle Jump для Flipper Zero, вертикальная ориентация.
//!
//! Архитектура:
//! - ввод: прямая подписка pubsub на input_events, атомики, ремап вертикали;
//! - рендер: главный поток пишет POD-снапшот, draw-callback его копирует;
//! - сон: строго `sys::furi_delay_ms` (см. AGENTS.md — busy-wait убивает устройство);
//! - звук/вибро неблокирующие, останавливаются по расписанию.

#![no_main]
#![no_std]

extern crate alloc;
extern crate flipperzero_alloc;
extern crate flipperzero_rt;

mod draw;
mod save;
mod sfx;

use alloc::boxed::Box;
use core::ffi::{c_void, CStr};
use core::sync::atomic::{AtomicU8, Ordering};

use flipperzero_rt::{entry, manifest};
use flipperzero_sys as sys;

use flipjump_core::game::{MAX_BULLETS, MAX_ENEMIES};
use flipjump_core::game::MAX_PLATFORMS;
use flipjump_core::{Game, Input, PlatformKind};

manifest!(name = "FlipJump", stack_size = 4096, has_icon = true, icon = "flipjump.icon");
entry!(main);

pub const SCENE_MENU: u8 = 0;
pub const SCENE_PLAYING: u8 = 1;
pub const SCENE_GAME_OVER: u8 = 2;
pub const SCENE_SHOP: u8 = 3;
pub const SCENE_SETTINGS: u8 = 4;
pub const SCENE_PAUSE: u8 = 5;

const MENU_ITEMS: u8 = 3;

/// u32 -> decimal в фиксированный буфер с NUL в конце. Без аллокаций.
pub fn fmt_u32(mut v: u32, buf: &mut [u8; 12]) {
    let mut tmp = [0u8; 10];
    let mut n = 0usize;
    if v == 0 {
        tmp[0] = b'0';
        n = 1;
    }
    while v > 0 {
        tmp[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    for j in 0..n {
        buf[j] = tmp[n - 1 - j];
    }
    buf[n] = 0;
}

/// Копируемый POD-снапшот всего, что нужно для отрисовки кадра.
#[derive(Clone, Copy)]
pub struct Snapshot {
    pub scene: u8,
    // геймплей
    pub player_x: f32,
    pub player_y: f32,
    pub score: u32,
    pub high_score: u32,
    pub run_coins: u32,
    pub coins_total: u32,
    pub platforms: [(f32, f32, u8, bool, bool); MAX_PLATFORMS],
    pub platform_count: usize,
    pub enemies: [(f32, f32, bool); MAX_ENEMIES],
    pub enemy_count: usize,
    pub bullets: [(f32, f32); MAX_BULLETS],
    pub bullet_count: usize,
    pub shop_scroll: i32,
    // меню/магазин/настройки
    pub menu_cursor: u8,
    pub skin_owned: u32,
    pub skin_selected: u8,
    pub sound_on: bool,
    pub vibro_on: bool,
    pub new_record: bool,
    /// счетчик кадров для анимаций
    pub anim: u8,
}

impl Snapshot {
    const EMPTY: Self = Self {
        scene: SCENE_MENU,
        player_x: 0.0,
        player_y: 0.0,
        score: 0,
        high_score: 0,
        run_coins: 0,
        coins_total: 0,
        platforms: [(0.0, 0.0, 0, false, false); MAX_PLATFORMS],
        platform_count: 0,
        enemies: [(0.0, 0.0, false); MAX_ENEMIES],
        enemy_count: 0,
        bullets: [(0.0, 0.0); MAX_BULLETS],
        bullet_count: 0,
        shop_scroll: 0,
        menu_cursor: 0,
        skin_owned: 1,
        skin_selected: 0,
        sound_on: true,
        vibro_on: true,
        new_record: false,
        anim: 0,
    };
}

struct Shared {
    /// бит0 = left held, бит1 = right held
    keys: AtomicU8,
    /// бит0 = ok, бит1 = back, бит2 = nav up, бит3 = nav down
    events: AtomicU8,
    /// double buffer: главный поток пишет неактивную копию и атомарно
    /// переключает индекс — tearing исключен (иначе полу-старые float
    /// дают мусорные координаты и артефакты вроде вертикальных полос)
    snap: [Snapshot; 2],
    snap_active: AtomicU8,
}

/// Ввод напрямую из input-сервиса. Ремап вертикали (корпус по часовой):
/// физический Up = вправо, Down = влево, Left = nav-up, Right = nav-down.
pub unsafe extern "C" fn pubsub_input_callback(value: *const c_void, context: *mut c_void) {
    unsafe {
        if value.is_null() || context.is_null() {
            return;
        }
        let sh = &*(context as *const Shared);
        let ev = &*(value as *const sys::InputEvent);

        let mut ev_bits = 0u8;
        if ev.type_ == sys::InputTypePress || ev.type_ == sys::InputTypeRepeat {
            if ev.key == sys::InputKeyDown {
                sh.keys.fetch_or(1, Ordering::Relaxed);
            } else if ev.key == sys::InputKeyUp {
                sh.keys.fetch_or(2, Ordering::Relaxed);
            } else if ev.key == sys::InputKeyLeft {
                ev_bits |= 4;
            } else if ev.key == sys::InputKeyRight {
                ev_bits |= 8;
            }
        } else if ev.type_ == sys::InputTypeRelease {
            if ev.key == sys::InputKeyDown {
                sh.keys.fetch_and(!1, Ordering::Relaxed);
            } else if ev.key == sys::InputKeyUp {
                sh.keys.fetch_and(!2, Ordering::Relaxed);
            }
        } else if ev.type_ == sys::InputTypeShort {
            if ev.key == sys::InputKeyBack {
                ev_bits |= 2;
            } else if ev.key == sys::InputKeyOk {
                ev_bits |= 1;
            }
        }
        if ev_bits != 0 {
            sh.events.fetch_or(ev_bits, Ordering::Relaxed);
        }
    }
}

pub unsafe extern "C" fn draw_callback(canvas: *mut sys::Canvas, context: *mut c_void) {
    unsafe {
        if context.is_null() {
            return;
        }
        let sh = &*(context as *const Shared);
        let idx = sh.snap_active.load(Ordering::Relaxed) as usize;
        let snap = sh.snap[idx];
        draw::draw(canvas, &snap);
    }
}

fn next_seed() -> u32 {
    static mut COUNTER: u32 = 0;
    unsafe {
        COUNTER = COUNTER.wrapping_add(1);
        sys::furi_get_tick() ^ COUNTER.wrapping_mul(0x9E37_79B9)
    }
}

fn main(_args: Option<&CStr>) -> i32 {
    unsafe {
        let shared = Box::leak(Box::new(Shared {
            keys: AtomicU8::new(0),
            events: AtomicU8::new(0),
            snap: [Snapshot::EMPTY, Snapshot::EMPTY],
            snap_active: AtomicU8::new(0),
        }));
        let ctx = shared as *mut Shared as *mut c_void;

        let view_port = sys::view_port_alloc();
        sys::view_port_draw_callback_set(view_port, Some(draw_callback), ctx);
        sys::view_port_set_orientation(view_port, sys::ViewPortOrientationVertical);

        let input_pubsub = sys::furi_record_open(c"input_events".as_ptr()) as *mut sys::FuriPubSub;
        let input_sub = sys::furi_pubsub_subscribe(input_pubsub, Some(pubsub_input_callback), ctx);

        let mut sfx = sfx::Sfx::new();
        let mut data = save::load();

        let mut scene = SCENE_MENU;
        let mut menu_cursor: u8 = 0;
        let mut shop_scroll: i32 = 0;
        let mut game = Game::new(next_seed());
        let mut new_record = false;
        let dt = 1.0f32 / 60.0;
        let mut beat: u8 = 0;

        {
            let gui = sys::furi_record_open(c"gui".as_ptr()) as *mut sys::Gui;
            sys::gui_add_view_port(gui, view_port, sys::GuiLayerFullscreen);

            loop {
                beat = beat.wrapping_add(1);

                let keys = shared.keys.load(Ordering::Relaxed);
                let events = shared.events.swap(0, Ordering::Relaxed);
                let ok = events & 1 != 0;
                let back = events & 2 != 0;
                let nav_up = events & 4 != 0;
                let nav_down = events & 8 != 0;

                match scene {
                    SCENE_MENU => {
                        if nav_up && menu_cursor > 0 {
                            menu_cursor -= 1;
                            sfx.beep(700.0, 20);
                        }
                        if nav_down && menu_cursor < MENU_ITEMS - 1 {
                            menu_cursor += 1;
                            sfx.beep(700.0, 20);
                        }
                        if ok {
                            sfx.beep(1000.0, 40);
                            match menu_cursor {
                                0 => {
                                    game = Game::new(next_seed());
                                    new_record = false;
                                    scene = SCENE_PLAYING;
                                }
                                1 => {
                                    menu_cursor = 0;
                                    shop_scroll = 0;
                                    scene = SCENE_SHOP;
                                }
                                _ => {
                                    menu_cursor = 0;
                                    scene = SCENE_SETTINGS;
                                }
                            }
                        }
                        if back {
                            break;
                        }
                    }
                    SCENE_PLAYING => {
                        if back {
                            menu_cursor = 0;
                            scene = SCENE_PAUSE;
                        }
                        if ok {
                            game.fire();
                        }
                        let input = Input { left: keys & 1 != 0, right: keys & 2 != 0 };
                        game.step(input, dt);

                        // звуки событий
                        let ev = game.events;
                        if ev & flipjump_core::EV_BOUNCE != 0 {
                            sfx.beep(500.0, 25);
                        }
                        if ev & flipjump_core::EV_SPRING != 0 {
                            sfx.beep(800.0, 60);
                        }
                        if ev & flipjump_core::EV_COIN != 0 {
                            sfx.beep(1300.0, 40);
                        }
                        if ev & flipjump_core::EV_STOMP != 0 {
                            sfx.beep(250.0, 50);
                        }
                        if ev & flipjump_core::EV_SHOT != 0 {
                            sfx.beep(1600.0, 25);
                        }
                        if ev & flipjump_core::EV_KILL != 0 {
                            sfx.beep(350.0, 70);
                        }
                        if ev & flipjump_core::EV_DEATH != 0 {
                            if data.vibro_on {
                                sfx.vibro(200);
                            }
                            if data.sound_on {
                                sfx.beep(180.0, 150);
                            }
                            // зачисляем монеты забега
                            data.coins += game.run_coins;
                            if game.score > data.high {
                                data.high = game.score;
                                new_record = true;
                            }
                            save::save(&data);
                            scene = SCENE_GAME_OVER;
                        }
                    }
                    SCENE_PAUSE => {
                        // игра заморожена: game.step не вызывается
                        if nav_up && menu_cursor > 0 {
                            menu_cursor -= 1;
                            sfx.beep(700.0, 20);
                        }
                        if nav_down && menu_cursor < 2 {
                            menu_cursor += 1;
                            sfx.beep(700.0, 20);
                        }
                        let mut choice = -1i32;
                        if ok {
                            choice = menu_cursor as i32;
                        } else if back {
                            choice = 0; // back = продолжить
                        }
                        if choice == 0 {
                            scene = SCENE_PLAYING;
                        } else if choice == 1 {
                            // выход в меню: монеты забега засчитываются
                            data.coins += game.run_coins;
                            if game.score > data.high {
                                data.high = game.score;
                            }
                            save::save(&data);
                            scene = SCENE_MENU;
                            menu_cursor = 0;
                        } else if choice == 2 {
                            // выход на рабочий стол: сохранить и завершить
                            data.coins += game.run_coins;
                            if game.score > data.high {
                                data.high = game.score;
                            }
                            save::save(&data);
                            break;
                        }
                    }
                    SCENE_GAME_OVER => {
                        if ok {
                            sfx.beep(1000.0, 40);
                            game = Game::new(next_seed());
                            new_record = false;
                            scene = SCENE_PLAYING;
                        }
                        if back {
                            scene = SCENE_MENU;
                            menu_cursor = 0;
                        }
                    }
                    SCENE_SHOP => {
                        if nav_up && menu_cursor > 0 {
                            menu_cursor -= 1;
                            sfx.beep(700.0, 20);
                        }
                        if nav_down && menu_cursor < draw::SKIN_COUNT - 1 {
                            menu_cursor += 1;
                            sfx.beep(700.0, 20);
                        }
                        // скролл следует за курсором
                        if (menu_cursor as i32) < shop_scroll {
                            shop_scroll = menu_cursor as i32;
                        }
                        if (menu_cursor as i32) >= shop_scroll + draw::SHOP_VISIBLE {
                            shop_scroll = menu_cursor as i32 - draw::SHOP_VISIBLE + 1;
                        }
                        if ok {
                            let i = menu_cursor;
                            let owned = data.owned & (1 << i) != 0;
                            if data.skin == i {
                                // уже используется
                            } else if owned {
                                data.skin = i;
                                sfx.beep(1000.0, 40);
                                save::save(&data);
                            } else if data.coins >= draw::SKIN_PRICES[i as usize] {
                                data.coins -= draw::SKIN_PRICES[i as usize];
                                data.owned |= 1 << i;
                                data.skin = i;
                                sfx.beep(1400.0, 60);
                                save::save(&data);
                            } else {
                                sfx.beep(150.0, 80); // не хватает монет
                            }
                        }
                        if back {
                            scene = SCENE_MENU;
                            menu_cursor = 1;
                        }
                    }
                    _ => {
                        // настройки
                        if nav_up && menu_cursor > 0 {
                            menu_cursor -= 1;
                            sfx.beep(700.0, 20);
                        }
                        if nav_down && menu_cursor < 1 {
                            menu_cursor += 1;
                            sfx.beep(700.0, 20);
                        }
                        if ok {
                            match menu_cursor {
                                0 => {
                                    data.sound_on = !data.sound_on;
                                    if data.sound_on {
                                        sfx.beep(900.0, 40);
                                    }
                                }
                                _ => {
                                    data.vibro_on = !data.vibro_on;
                                    if data.vibro_on {
                                        sfx.vibro(120);
                                    }
                                }
                            }
                            save::save(&data);
                        }
                        if back {
                            scene = SCENE_MENU;
                            menu_cursor = 2;
                        }
                    }
                }

                // снапшот для рендера
                let mut snap = Snapshot {
                    scene,
                    player_x: game.player.x,
                    player_y: game.player.y - game.camera_y,
                    score: game.score,
                    high_score: data.high,
                    run_coins: game.run_coins,
                    coins_total: data.coins,
                    skin_owned: data.owned,
                    skin_selected: data.skin,
                    sound_on: data.sound_on,
                    vibro_on: data.vibro_on,
                    new_record,
                    menu_cursor,
                    shop_scroll,
                    anim: beat,
                    ..Snapshot::EMPTY
                };
                let mut count = 0;
                for p in game.platforms.iter() {
                    if !p.active || count >= MAX_PLATFORMS {
                        continue;
                    }
                    let kind = match p.kind {
                        PlatformKind::Static => 0u8,
                        PlatformKind::Moving { .. } => 1u8,
                        PlatformKind::Breakable { broken: false } => 2u8,
                        PlatformKind::Breakable { broken: true } => 3u8,
                    };
                    let has_coin = p.coin_y < f32::MAX;
                    snap.platforms[count] = (p.x, p.y - game.camera_y, kind, p.has_spring, has_coin);
                    count += 1;
                }
                snap.platform_count = count;
                let mut ecount = 0;
                for e in game.enemies.iter() {
                    if e.alive && ecount < MAX_ENEMIES {
                        snap.enemies[ecount] = (e.x, e.y - game.camera_y, e.armored());
                        ecount += 1;
                    }
                }
                snap.enemy_count = ecount;
                let mut bcount = 0;
                for b in game.bullets.iter() {
                    if b.active && bcount < MAX_BULLETS {
                        snap.bullets[bcount] = (b.x, b.y - game.camera_y);
                        bcount += 1;
                    }
                }
                snap.bullet_count = bcount;

                let inactive = 1 - shared.snap_active.load(Ordering::Relaxed);
                shared.snap[inactive as usize] = snap;
                shared.snap_active.store(inactive, Ordering::Relaxed);

                sfx.enabled = data.sound_on;
                sfx.tick();

                let interval = if scene == SCENE_PLAYING { 2 } else { 4 };
                if beat % interval == 0 {
                    sys::view_port_update(view_port);
                }
                // ВАЖНО: furi_delay_ms — реальный сон. Никаких furi_delay_us в циклах!
                sys::furi_delay_ms(16);
            }

            save::save(&data);
            sys::furi_pubsub_unsubscribe(input_pubsub, input_sub);
            sys::furi_record_close(c"input_events".as_ptr());
            sys::view_port_enabled_set(view_port, false);
            sys::gui_remove_view_port(gui, view_port);
            sys::furi_record_close(c"gui".as_ptr());
        }
        sys::view_port_free(view_port);
        sfx.release();
        // Shared намеренно не освобождаем (см. AGENTS.md).
    }

    0
}
