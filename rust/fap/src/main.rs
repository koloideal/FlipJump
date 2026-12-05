//! flipjump — Doodle Jump для Flipper Zero, вертикальная ориентация.
//!
//! Архитектура (исправляет гонку данных C-версии):
//! - ввод: input-callback (GUI-поток) только защелкивает состояние клавиш
//!   в Shared под мьютексом; игровая логика читает его в главном потоке;
//! - рендер: главный поток после каждого шага пишет компактный Snapshot
//!   под мьютексом; draw-callback копирует его и рисует по локальной копии.
//!   Игровое состояние никогда не покидает главный поток.

#![no_main]
#![no_std]

extern crate alloc;
extern crate flipperzero_alloc;
extern crate flipperzero_rt;

use alloc::boxed::Box;
use alloc::format;
use core::ffi::{c_void, CStr};
use core::time::Duration;

use flipperzero::furi::thread::sleep;
use flipperzero_rt::{entry, manifest};
use flipperzero_sys as sys;
use flipperzero_sys::furi::UnsafeRecord;

use flipjump_core::game::MAX_PLATFORMS;
use flipjump_core::{Game, Input, PlatformKind};

manifest!(name = "flipjump");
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

/// Копируемый POD-снапшот всего, что нужно для отрисовки кадра.
/// screen-координаты предвычислены в главном потоке.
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
    };
}

struct Shared {
    mutex: *mut sys::FuriMutex,
    left: bool,
    right: bool,
    ok_event: bool,
    back_event: bool,
    quit: bool,
    snap: Snapshot,
}

fn lock(sh: &Shared) {
    unsafe {
        sys::furi_mutex_acquire(sh.mutex, u32::MAX);
    }
}

fn unlock(sh: &Shared) {
    unsafe {
        sys::furi_mutex_release(sh.mutex);
    }
}

pub unsafe extern "C" fn input_callback(event: *mut sys::InputEvent, context: *mut c_void) {
    unsafe {
        if event.is_null() || context.is_null() {
            return;
        }
        let sh = &mut *(context as *mut Shared);
        let ev = &*event;
        lock(sh);
        match ev.type_ {
            sys::InputTypePress => {
                if ev.key == sys::InputKeyLeft {
                    sh.left = true;
                } else if ev.key == sys::InputKeyRight {
                    sh.right = true;
                }
            }
            sys::InputTypeRelease => {
                if ev.key == sys::InputKeyLeft {
                    sh.left = false;
                } else if ev.key == sys::InputKeyRight {
                    sh.right = false;
                }
            }
            sys::InputTypeShort => {
                if ev.key == sys::InputKeyBack {
                    sh.back_event = true;
                } else if ev.key == sys::InputKeyOk {
                    sh.ok_event = true;
                }
            }
            _ => {}
        }
        unlock(sh);
    }
}

pub unsafe extern "C" fn draw_callback(canvas: *mut sys::Canvas, context: *mut c_void) {
    unsafe {
        if context.is_null() {
            return;
        }
        let sh = &mut *(context as *mut Shared);
        lock(sh);
        let snap = sh.snap;
        unlock(sh);

        sys::canvas_clear(canvas);
        sys::canvas_set_font(canvas, sys::FontSecondary);

        match snap.scene {
            SCENE_MENU => {
                sys::canvas_set_font(canvas, sys::FontPrimary);
                sys::canvas_draw_str(canvas, 6, 32, c"flipjump".as_ptr());
                sys::canvas_set_font(canvas, sys::FontSecondary);
                sys::canvas_draw_str(canvas, 4, 52, c"press OK".as_ptr());
                sys::canvas_draw_str(canvas, 4, 60, c"best:".as_ptr());
                sys::canvas_draw_str(canvas, 34, 60, snap.high_text.as_ptr() as *const core::ffi::c_char);
                sys::canvas_draw_str(canvas, 4, 118, c"back - exit".as_ptr());
            }
            SCENE_PLAYING => {
                // платформы
                for i in 0..snap.platform_count {
                    let (x, y, kind, spring) = snap.platforms[i];
                    if y < -6.0 || y > 134.0 {
                        continue;
                    }
                    let (xi, yi) = (x as i32, y as i32);
                    match kind {
                        0 => {
                            sys::canvas_draw_box(canvas, xi, yi, 20, 4);
                        }
                        1 => {
                            // движущаяся — рамка с точкой в центре
                            sys::canvas_draw_frame(canvas, xi, yi, 20, 4);
                            sys::canvas_draw_dot(canvas, xi + 10, yi + 2);
                        }
                        _ => {
                            // ломающаяся — рамка с трещиной
                            sys::canvas_draw_frame(canvas, xi, yi, 20, 4);
                            sys::canvas_draw_line(canvas, xi + 6, yi, xi + 10, yi + 3);
                            sys::canvas_draw_line(canvas, xi + 10, yi + 3, xi + 14, yi);
                        }
                    }
                    if spring {
                        sys::canvas_draw_box(canvas, xi + 7, yi - 3, 6, 3);
                    }
                }
                // игрок: тело 10x10, глаза
                let px = snap.player_x as i32 - 5;
                let py = snap.player_y as i32;
                sys::canvas_draw_box(canvas, px, py, 10, 10);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                sys::canvas_draw_dot(canvas, px + 3, py + 3);
                sys::canvas_draw_dot(canvas, px + 6, py + 3);
                sys::canvas_set_color(canvas, sys::ColorBlack);
                // счет
                sys::canvas_draw_str(canvas, 2, 8, snap.score_text.as_ptr() as *const core::ffi::c_char);
            }
            _ => {
                // game over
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
    unsafe {
        let storage = sys::furi_record_open(c"storage".as_ptr()) as *mut sys::Storage;
        let file = sys::storage_file_alloc(storage);
        let mut result = 0u32;
        if sys::storage_file_open(file, SAVE_PATH.as_ptr(), sys::FSAM_READ, sys::FSOM_OPEN_EXISTING) {
            let mut buf = [0u8; 16];
            let n = sys::storage_file_read(file, buf.as_mut_ptr() as *mut c_void, buf.len());
            if n > 0 {
                if let Ok(s) = core::str::from_utf8(&buf[..n]) {
                    result = s.trim().parse().unwrap_or(0);
                }
            }
        }
        sys::storage_file_close(file);
        sys::storage_file_free(file);
        sys::furi_record_close(c"storage".as_ptr());
        result
    }
}

fn save_high_score(score: u32) {
    unsafe {
        let storage = sys::furi_record_open(c"storage".as_ptr()) as *mut sys::Storage;
        sys::storage_common_mkdir(storage, SAVE_DIR.as_ptr());
        let file = sys::storage_file_alloc(storage);
        if sys::storage_file_open(file, SAVE_PATH.as_ptr(), sys::FSAM_WRITE, sys::FSOM_CREATE_ALWAYS) {
            let s = format!("{score}");
            sys::storage_file_write(file, s.as_ptr() as *const c_void, s.len());
        }
        sys::storage_file_close(file);
        sys::storage_file_free(file);
        sys::furi_record_close(c"storage".as_ptr());
    }
}

fn main(_args: Option<&CStr>) -> i32 {
    unsafe {
        let shared = Box::leak(Box::new(Shared {
            mutex: sys::furi_mutex_alloc(sys::FuriMutexTypeNormal),
            left: false,
            right: false,
            ok_event: false,
            back_event: false,
            quit: false,
            snap: Snapshot::EMPTY,
        }));
        let ctx = shared as *mut Shared as *mut c_void;

        let view_port = sys::view_port_alloc();
        sys::view_port_draw_callback_set(view_port, Some(draw_callback), ctx);
        sys::view_port_input_callback_set(view_port, Some(input_callback), ctx);
        sys::view_port_set_orientation(view_port, sys::ViewPortOrientationVertical);

        let mut high_score = load_high_score();

        {
            let gui = UnsafeRecord::open(c"gui");
            sys::gui_add_view_port(gui.as_ptr(), view_port, sys::GuiLayerFullscreen);

            let mut scene = SCENE_MENU;
            let mut game = Game::new(sys::furi_hal_random_get());
            let dt = 1.0f32 / 60.0;

            loop {
                // --- читаем защелкнутый ввод ---
                lock(shared);
                let input = Input { left: shared.left, right: shared.right };
                let ok = shared.ok_event;
                let back = shared.back_event;
                shared.ok_event = false;
                shared.back_event = false;
                let quit = shared.quit;
                unlock(shared);

                if back || quit {
                    break; // back выходит из приложения в любой сцене
                }

                // --- логика сцен ---
                match scene {
                    SCENE_MENU => {
                        if ok {
                            game = Game::new(sys::furi_hal_random_get());
                            scene = SCENE_PLAYING;
                        }
                    }
                    SCENE_PLAYING => {
                        game.step(input, dt);
                        if game.is_dead() {
                            if game.score > high_score {
                                high_score = game.score;
                                save_high_score(high_score);
                            }
                            scene = SCENE_GAME_OVER;
                        }
                    }
                    _ => {
                        if ok {
                            game = Game::new(sys::furi_hal_random_get());
                            scene = SCENE_PLAYING;
                        }
                    }
                }

                // --- пишем снапшот для рендера ---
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
                        PlatformKind::Breakable { .. } => 2u8,
                    };
                    snap.platforms[count] = (p.x, p.y - game.camera_y, kind, p.has_spring);
                    count += 1;
                }
                snap.platform_count = count;
                fmt_u32(game.score, &mut snap.score_text);
                fmt_u32(high_score, &mut snap.high_text);
                if scene != SCENE_PLAYING {
                    fmt_u32(high_score, &mut snap.high_text);
                }

                lock(shared);
                shared.snap = snap;
                unlock(shared);

                sys::view_port_update(view_port);
                sleep(Duration::from_millis(16));
            }

            sys::gui_remove_view_port(gui.as_ptr(), view_port);
        }
        sys::view_port_free(view_port);
        // Shared намеренно не освобождаем: одноразовая утечка ~200 байт
        // исключает use-after-free, если GUI-поток вызовет callback
        // в момент teardown. Память вернется при выгрузке приложения системой.
    }

    0
}
