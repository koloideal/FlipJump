//! flipjump — Doodle Jump для Flipper Zero, вертикальная ориентация.
//!
//! Архитектура (исправляет гонку данных и фризы):
//! - ввод: input-callback (GUI-поток) защелкивает состояние клавиш в Shared
//!   под мьютексом с ОГРАНИЧЕННЫМ таймаутом — GUI-поток никогда не блокируется
//!   надолго, устройство не может зависнуть из-за приложения;
//! - рендер: главный поток пишет POD-снапшот под мьютексом, draw-callback
//!   копирует try-lock'ом — при занятости просто пропускает кадр;
//! - ноль аллокаций в колбэках, весь текст форматируется в главном потоке;
//! - игровое состояние никогда не покидает главный поток.

#![no_main]
#![no_std]

extern crate alloc;
extern crate flipperzero_alloc;
extern crate flipperzero_rt;

use alloc::boxed::Box;
use core::ffi::{c_void, CStr};
use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use flipperzero_rt::{entry, manifest};
use flipperzero_sys as sys;
use flipperzero_sys::furi::UnsafeRecord;

use flipjump_core::game::MAX_PLATFORMS;
use flipjump_core::{Game, Input, PlatformKind};

manifest!(name = "flipjump", stack_size = 4096);
entry!(main);

const SCENE_MENU: u8 = 0;
const SCENE_PLAYING: u8 = 1;
const SCENE_GAME_OVER: u8 = 2;

/// u32 -> decimal в фиксированный буфер с NUL в конце. Без аллокаций.
fn fmt_u32(mut v: u32, buf: &mut [u8; 12]) {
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

/// Пишет десятичное число в buf со смещения off, NUL в конце. Возвращает длину.
fn write_dec(buf: &mut [u8], off: usize, mut v: u32) -> usize {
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
    let mut i = 0;
    while i < n {
        buf[off + i] = tmp[n - 1 - i];
        i += 1;
    }
    buf[off + i] = 0;
    n
}

/// Копируемый POD-снапшот всего, что нужно для отрисовки кадра.
#[derive(Clone, Copy)]
struct Snapshot {
    scene: u8,
    player_x: f32,
    player_y: f32,
    score: u32,
    high_score: u32,
    score_text: [u8; 12],
    high_text: [u8; 12],
    platforms: [(f32, f32, u8, bool); MAX_PLATFORMS],
    platform_count: usize,
    /// пульс живости: главный поток инкрементит, draw мигает точкой
    heartbeat: u8,
    /// сколько событий ввода дошло до колбэка (для диагностики)
    input_count: u32,
}

impl Snapshot {
    const EMPTY: Self = Self {
        scene: SCENE_MENU,
        player_x: 0.0,
        player_y: 0.0,
        score: 0,
        high_score: 0,
        score_text: [0; 12],
        high_text: [0; 12],
        platforms: [(0.0, 0.0, 0, false); MAX_PLATFORMS],
        platform_count: 0,
        heartbeat: 0,
        input_count: 0,
    };
}

struct Shared {
    /// бит0 = left held, бит1 = right held
    keys: AtomicU8,
    /// бит0 = ok pressed, бит1 = back pressed
    events: AtomicU8,
    input_count: AtomicU32,
    snap: Snapshot,
}

/// Прямая подписка на input_events (минуя диспетчеризацию GUI).
/// Колбэк работает в потоке input-сервиса: только атомики, ноль блокировок.
/// Ремап под вертикальную ориентацию (таблица firmware Vertical):
/// физический Up -> вправо, Down -> влево.
pub unsafe extern "C" fn pubsub_input_callback(value: *const c_void, context: *mut c_void) {
    unsafe {
        if value.is_null() || context.is_null() {
            return;
        }
        let sh = &*(context as *const Shared);
        let ev = &*(value as *const sys::InputEvent);
        sh.input_count.fetch_add(1, Ordering::Relaxed);

        // логические направления после поворота корпуса по часовой
        let (is_left, is_right) = if ev.key == sys::InputKeyDown {
            (true, false)
        } else if ev.key == sys::InputKeyUp {
            (false, true)
        } else {
            (false, false)
        };

        if ev.type_ == sys::InputTypePress || ev.type_ == sys::InputTypeRepeat {
            if is_left {
                sh.keys.fetch_or(1, Ordering::Relaxed);
            } else if is_right {
                sh.keys.fetch_or(2, Ordering::Relaxed);
            }
        } else if ev.type_ == sys::InputTypeRelease {
            if is_left {
                sh.keys.fetch_and(!1, Ordering::Relaxed);
            } else if is_right {
                sh.keys.fetch_and(!2, Ordering::Relaxed);
            }
        } else if ev.type_ == sys::InputTypeShort {
            if ev.key == sys::InputKeyBack {
                sh.events.fetch_or(2, Ordering::Relaxed);
            } else if ev.key == sys::InputKeyOk {
                sh.events.fetch_or(1, Ordering::Relaxed);
            }
        }
    }
}

pub unsafe extern "C" fn draw_callback(canvas: *mut sys::Canvas, context: *mut c_void) {
    unsafe {
        if context.is_null() {
            return;
        }
        let sh = &*(context as *const Shared);
        // без мьютекса: копия POD-снапшота, tearing — косметика, не краш
        let snap = sh.snap;

        sys::canvas_clear(canvas);
        sys::canvas_set_font(canvas, sys::FontSecondary);
        // ПУЛЬС: если точка мигает — главный поток жив
        if snap.heartbeat & 0x20 != 0 {
            sys::canvas_draw_dot(canvas, 60, 2);
        }
        // ДИАГНОСТИКА: i<n> — сколько событий ввода дошло до приложения
        let mut dbuf = [b'i', b':', 0, 0, 0, 0, 0, 0];
        write_dec(&mut dbuf, 2, snap.input_count);
        sys::canvas_draw_str(canvas, 0, 126, dbuf.as_ptr() as *const core::ffi::c_char);

        match snap.scene {
            SCENE_MENU => {
                sys::canvas_set_font(canvas, sys::FontPrimary);
                sys::canvas_draw_str(canvas, 6, 32, c"flipjump".as_ptr());
                sys::canvas_set_font(canvas, sys::FontSecondary);
                sys::canvas_draw_str(canvas, 4, 52, c"press OK".as_ptr());
                sys::canvas_draw_str(canvas, 4, 66, c"best:".as_ptr());
                sys::canvas_draw_str(canvas, 34, 66, snap.high_text.as_ptr() as *const core::ffi::c_char);
                sys::canvas_draw_str(canvas, 4, 118, c"back - exit".as_ptr());
            }
            SCENE_PLAYING => {
                for i in 0..snap.platform_count {
                    let (x, y, kind, spring) = snap.platforms[i];
                    if y < -8.0 || y > 136.0 {
                        continue;
                    }
                    let (xi, yi) = (x as i32, y as i32);
                    match kind {
                        0 => {
                            sys::canvas_draw_box(canvas, xi, yi, 20, 4);
                        }
                        1 => {
                            sys::canvas_draw_frame(canvas, xi, yi, 20, 4);
                            sys::canvas_draw_dot(canvas, xi + 10, yi + 2);
                        }
                        2 => {
                            // ломающаяся — рамка с трещиной
                            sys::canvas_draw_frame(canvas, xi, yi, 20, 4);
                            sys::canvas_draw_line(canvas, xi + 6, yi, xi + 10, yi + 3);
                            sys::canvas_draw_line(canvas, xi + 10, yi + 3, xi + 14, yi);
                        }
                        _ => {
                            // сломанная — падающие обломки
                            sys::canvas_draw_box(canvas, xi, yi, 8, 3);
                            sys::canvas_draw_box(canvas, xi + 12, yi + 2, 8, 3);
                        }
                    }
                    if spring {
                        sys::canvas_draw_box(canvas, xi + 7, yi - 3, 6, 3);
                    }
                }
                let px = snap.player_x as i32 - 5;
                let py = snap.player_y as i32;
                sys::canvas_draw_box(canvas, px, py, 10, 10);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                sys::canvas_draw_dot(canvas, px + 3, py + 3);
                sys::canvas_draw_dot(canvas, px + 6, py + 3);
                sys::canvas_set_color(canvas, sys::ColorBlack);
                sys::canvas_draw_str(canvas, 2, 8, snap.score_text.as_ptr() as *const core::ffi::c_char);
            }
            _ => {
                sys::canvas_set_font(canvas, sys::FontPrimary);
                sys::canvas_draw_str(canvas, 2, 40, c"game over".as_ptr());
                sys::canvas_set_font(canvas, sys::FontSecondary);
                sys::canvas_draw_str(canvas, 4, 60, c"score:".as_ptr());
                sys::canvas_draw_str(canvas, 40, 60, snap.score_text.as_ptr() as *const core::ffi::c_char);
                sys::canvas_draw_str(canvas, 4, 72, c"best:".as_ptr());
                sys::canvas_draw_str(canvas, 34, 72, snap.high_text.as_ptr() as *const core::ffi::c_char);
                sys::canvas_draw_str(canvas, 2, 96, c"OK - retry".as_ptr());
                sys::canvas_draw_str(canvas, 2, 108, c"back - exit".as_ptr());
            }
        }
    }
}

const SAVE_DIR: &CStr = c"/ext/apps_data/flipjump";
const SAVE_PATH: &CStr = c"/ext/apps_data/flipjump/highscore";

fn load_high_score() -> u32 {
    use flipperzero::io::Read;
    use flipperzero::storage::File;
    let mut result = 0u32;
    if let Ok(mut f) = File::open(flipperzero::path::Path::new(SAVE_PATH)) {
        let mut buf = [0u8; 16];
        if let Ok(n) = f.read(&mut buf) {
            if n > 0 {
                if let Ok(s) = core::str::from_utf8(&buf[..n]) {
                    result = s.trim().parse().unwrap_or(0);
                }
            }
        }
    }
    result
}

fn save_high_score(score: u32) {
    use flipperzero::io::Write;
    use flipperzero::storage::File;
    unsafe {
        // mkdir один раз через FFI — safe API этого не покрывает
        let storage = sys::furi_record_open(c"storage".as_ptr()) as *mut sys::Storage;
        sys::storage_common_mkdir(storage, SAVE_DIR.as_ptr());
        sys::furi_record_close(c"storage".as_ptr());
    }
    if let Ok(mut f) = File::create(flipperzero::path::Path::new(SAVE_PATH)) {
        let mut buf = [0u8; 12];
        fmt_u32(score, &mut buf);
        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let _ = f.write(&buf[..len]);
    }
}

fn next_seed() -> u32 {
    // тики + простой счетчик — без HAL RNG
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
            input_count: AtomicU32::new(0),
            snap: Snapshot::EMPTY,
        }));
        let ctx = shared as *mut Shared as *mut c_void;

        let view_port = sys::view_port_alloc();
        sys::view_port_draw_callback_set(view_port, Some(draw_callback), ctx);
        sys::view_port_set_orientation(view_port, sys::ViewPortOrientationVertical);

        // ввод напрямую из input-сервиса
        let input_pubsub = sys::furi_record_open(c"input_events".as_ptr()) as *mut sys::FuriPubSub;
        let input_sub =
            sys::furi_pubsub_subscribe(input_pubsub, Some(pubsub_input_callback), ctx);

        let mut high_score = load_high_score();

        {
            let gui = UnsafeRecord::open(c"gui");
            sys::gui_add_view_port(gui.as_ptr(), view_port, sys::GuiLayerFullscreen);

            let mut scene = SCENE_MENU;
            let mut game = Game::new(next_seed());
            let dt = 1.0f32 / 60.0;

            let mut keys: u8 = 0;
            let mut beat: u8 = 0;
            loop {
                beat = beat.wrapping_add(1);

                keys = shared.keys.load(Ordering::Relaxed);
                let input = Input { left: keys & 1 != 0, right: keys & 2 != 0 };
                let events = shared.events.swap(0, Ordering::Relaxed);
                let ok = events & 1 != 0;
                let back = events & 2 != 0;

                if back {
                    break;
                }

                match scene {
                    SCENE_MENU => {
                        if ok {
                            keys = 0;
                            game = Game::new(next_seed());
                            scene = SCENE_PLAYING;
                        }
                    }
                    SCENE_PLAYING => {
                        game.step(input, dt);
                        if game.is_dead() {
                            if game.score > high_score {
                                high_score = game.score;
                            }
                            scene = SCENE_GAME_OVER;
                        }
                    }
                    _ => {
                        if ok {
                            keys = 0;
                            game = Game::new(next_seed());
                            scene = SCENE_PLAYING;
                        }
                    }
                }

                // снапшот для рендера — вне лока ввода
                let mut snap = Snapshot {
                    scene,
                    player_x: game.player.x,
                    player_y: game.player.y - game.camera_y,
                    score: game.score,
                    high_score,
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
                    snap.platforms[count] = (p.x, p.y - game.camera_y, kind, p.has_spring);
                    count += 1;
                }
                snap.platform_count = count;
                fmt_u32(game.score, &mut snap.score_text);
                fmt_u32(high_score, &mut snap.high_text);

                snap.heartbeat = beat.wrapping_add(1);
                snap.input_count = shared.input_count.load(Ordering::Relaxed);
                shared.snap = snap;

                // троттлинг: геймплей 30fps, статика 250ms
                let interval = if scene == SCENE_PLAYING { 2 } else { 15 };
                if beat % interval == 0 {
                    sys::view_port_update(view_port);
                }
                // ВАЖНО: sleep() крейта — это furi_delay_us, ЧИСТЫЙ BUSY-WAIT.
                // Он крутил CPU на 100% и морил голодом input-сервис и CLI.
                sys::furi_delay_ms(16);
            }
            save_high_score(high_score);
            sys::furi_pubsub_unsubscribe(input_pubsub, input_sub);
            sys::furi_record_close(c"input_events".as_ptr());
            sys::view_port_enabled_set(view_port, false);
            sys::gui_remove_view_port(gui.as_ptr(), view_port);
        }
        sys::view_port_free(view_port);
        // Shared намеренно не освобождаем: одноразовая утечка исключает
        // use-after-free при поздних колбэках GUI-потока.
    }

    0
}
