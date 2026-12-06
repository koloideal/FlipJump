//! Отрисовка всех сцен FlipJump. Только примитивы canvas, ноль аллокаций.
//!
//! Экран вертикальный: 64 x 128. Все строки позиционируются через
//! canvas_string_width — хардкод ширины запрещен, иначе налезания.

use flipperzero_sys as sys;

use crate::{Snapshot, SCENE_GAME_OVER, SCENE_MENU, SCENE_PAUSE, SCENE_PLAYING, SCENE_SHOP};

pub const SKIN_COUNT: u8 = 10;
pub const SKIN_NAMES: [&[u8]; 10] = [
    b"basic\0", b"ghost\0", b"robot\0", b"frog\0", b"king\0",
    b"ninja\0", b"alien\0", b"cat\0", b"skull\0", b"ufo\0",
];
pub const SKIN_PRICES: [u32; 10] = [0, 50, 120, 200, 350, 500, 700, 1000, 1500, 2500];
/// Видимых строк магазина на экране.
pub const SHOP_VISIBLE: i32 = 5;

const MENU_ITEMS: [&[u8]; 3] = [b"play\0", b"skins\0", b"settings\0"];

const W: i32 = 64;

fn cw(canvas: *mut sys::Canvas, s: *const core::ffi::c_char) -> i32 {
    unsafe { sys::canvas_string_width(canvas, s) as i32 }
}

/// Центрированный текст. Шрифт должен быть выставлен заранее.
unsafe fn centered(canvas: *mut sys::Canvas, s: *const core::ffi::c_char, y: i32) {
    unsafe {
        let x = (W - cw(canvas, s)) / 2;
        sys::canvas_draw_str(canvas, x, y, s);
    }
}

/// Текст с правым краем в rx.
unsafe fn right_aligned(canvas: *mut sys::Canvas, s: *const core::ffi::c_char, y: i32, rx: i32) {
    unsafe {
        sys::canvas_draw_str(canvas, rx - cw(canvas, s), y, s);
    }
}

/// Заголовок-баннер: черная плашка точно по ширине текста, по центру.
pub unsafe fn banner(canvas: *mut sys::Canvas, text: *const core::ffi::c_char, y: i32) {
    unsafe {
        sys::canvas_set_font(canvas, sys::FontPrimary);
        let w = cw(canvas, text) + 8;
        let x = ((W - w) / 2).max(0);
        cbox(canvas, x, y, w, 12);
        sys::canvas_set_color(canvas, sys::ColorWhite);
        sys::canvas_draw_str(canvas, x + 4, y + 9, text);
        sys::canvas_set_color(canvas, sys::ColorBlack);
    }
}


const H: i32 = 128;

/// box с клиппингом под экран 64x128.
fn cbox(canvas: *mut sys::Canvas, x: i32, y: i32, w: i32, h: i32) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(W);
    let y1 = (y + h).min(H);
    if x1 > x0 && y1 > y0 {
        unsafe {
            sys::canvas_draw_box(canvas, x0, y0, (x1 - x0) as usize, (y1 - y0) as usize);
        }
    }
}

/// frame (контур) с клиппингом: рисуем как 4 линии.
fn cframe(canvas: *mut sys::Canvas, x: i32, y: i32, w: i32, h: i32) {
    cline(canvas, x, y, x + w - 1, y);
    cline(canvas, x, y + h - 1, x + w - 1, y + h - 1);
    cline(canvas, x, y, x, y + h - 1);
    cline(canvas, x + w - 1, y, x + w - 1, y + h - 1);
}

/// линия с клиппингом: концы прижимаются в экран (для коротких
/// сегментов искажение незаметно, зато ничего не уходит в unsigned-wrap).
fn cline(canvas: *mut sys::Canvas, x1: i32, y1: i32, x2: i32, y2: i32) {
    let cx = |v: i32| v.clamp(0, W - 1);
    let cy = |v: i32| v.clamp(0, H - 1);
    unsafe {
        sys::canvas_draw_line(canvas, cx(x1), cy(y1), cx(x2), cy(y2));
    }
}

/// точка, только если внутри экрана.
fn cdot(canvas: *mut sys::Canvas, x: i32, y: i32) {
    if x >= 0 && x < W && y >= 0 && y < H {
        unsafe {
            sys::canvas_draw_dot(canvas, x, y);
        }
    }
}

/// диск: рисуем только если целиком в экране (краевые артефакты дороже).
fn cdisc(canvas: *mut sys::Canvas, x: i32, y: i32, r: i32) {
    if x - r >= 0 && x + r < W && y - r >= 0 && y + r < H {
        unsafe {
            sys::canvas_draw_disc(canvas, x, y, r as usize);
        }
    }
}

/// Пиксельный логотип FLIPJUMP: шрифт 3x5, масштаб x2, буквы по дуге прыжка.
pub unsafe fn logo(canvas: *mut sys::Canvas) {
    fn glyph(c: u8) -> [u8; 5] {
        match c {
            b'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
            b'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
            b'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
            b'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
            b'J' => [0b001, 0b001, 0b001, 0b101, 0b010],
            b'U' => [0b101, 0b101, 0b101, 0b101, 0b111],
            b'M' => [0b101, 0b111, 0b101, 0b101, 0b101],
            _ => [0; 5],
        }
    }
    unsafe {
        // дуга прыжка: центральные буквы выше
        let arc = [4i32, 2, 1, 0, 0, 1, 2, 4];
        for (i, c) in b"FLIPJUMP".iter().enumerate() {
            let g = glyph(*c);
            let lx = 4 + i as i32 * 7;
            let ly = 6 + arc[i];
            for row in 0..5i32 {
                for col in 0..3i32 {
                    if g[row as usize] & (0b100 >> col) != 0 {
                        cbox(canvas, lx + col * 2, ly + row * 2, 2, 2);
                    }
                }
            }
        }
    }
}

/// Монетка: диск с бликом. x,y = центр.
pub unsafe fn coin(canvas: *mut sys::Canvas, x: i32, y: i32) {
    unsafe {
        cdisc(canvas, x, y, 3);
        sys::canvas_set_color(canvas, sys::ColorWhite);
        cdot(canvas, x - 1, y - 1);
        sys::canvas_set_color(canvas, sys::ColorBlack);
    }
}

/// Центрированная группа "рекорд | монетка + число".
unsafe fn stats_centered(canvas: *mut sys::Canvas, high: u32, coins: u32, y: i32) {
    unsafe {
        let mut hb = [0u8; 12];
        let mut cb = [0u8; 12];
        crate::fmt_u32(high, &mut hb);
        crate::fmt_u32(coins, &mut cb);
        let hp = hb.as_ptr() as *const core::ffi::c_char;
        let cp = cb.as_ptr() as *const core::ffi::c_char;
        let hw = cw(canvas, hp);
        let cw2 = cw(canvas, cp);
        // группа: рекорд + зазор(4) + разделитель(1) + зазор(4) + монетка(6) + зазор(2) + число
        let total = hw + 4 + 1 + 4 + 6 + 2 + cw2;
        let mut x = (W - total) / 2;
        sys::canvas_draw_str(canvas, x, y, hp);
        x += hw + 4;
        cline(canvas, x, y - 6, x, y);
        x += 5;
        coin(canvas, x + 3, y - 4);
        sys::canvas_draw_str(canvas, x + 8, y, cp);
    }
}

/// Центрированная группа "монетка + число".
unsafe fn coin_count_centered(canvas: *mut sys::Canvas, value: u32, y: i32) {
    unsafe {
        let mut buf = [0u8; 12];
        crate::fmt_u32(value, &mut buf);
        let ptr = buf.as_ptr() as *const core::ffi::c_char;
        let nw = cw(canvas, ptr);
        // группа: иконка(6) + зазор(2) + число
        let total = 6 + 2 + nw;
        let x0 = (W - total) / 2;
        coin(canvas, x0 + 3, y - 4);
        sys::canvas_draw_str(canvas, x0 + 8, y, ptr);
    }
}

/// Игрок со скином skin (0..4), px/py = левый верх угла 10x10.
pub unsafe fn player(canvas: *mut sys::Canvas, px: i32, py: i32, skin: u8) {
    unsafe {
        match skin {
            1 => {
                // ghost: контур, глаза-точки, хвостик
                cframe(canvas, px, py, 10, 10);
                cdisc(canvas, px + 3, py + 4, 1);
                cdisc(canvas, px + 7, py + 4, 1);
                cline(canvas, px + 1, py + 9, px + 2, py + 11);
            }
            2 => {
                // robot: антенна, квадратные глаза
                cbox(canvas, px, py + 1, 10, 9);
                cline(canvas, px + 5, py + 1, px + 5, py - 2);
                cdisc(canvas, px + 5, py - 3, 1);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                cbox(canvas, px + 2, py + 3, 2, 2);
                cbox(canvas, px + 6, py + 3, 2, 2);
                sys::canvas_set_color(canvas, sys::ColorBlack);
            }
            3 => {
                // frog: широкий, глаза навыкате
                cbox(canvas, px - 1, py + 2, 12, 8);
                cdisc(canvas, px + 2, py + 2, 2);
                cdisc(canvas, px + 8, py + 2, 2);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                cdisc(canvas, px + 2, py + 2, 1);
                cdisc(canvas, px + 8, py + 2, 1);
                sys::canvas_set_color(canvas, sys::ColorBlack);
            }
            4 => {
                // king: корона
                cbox(canvas, px, py + 3, 10, 7);
                cline(canvas, px + 1, py + 3, px + 1, py);
                cline(canvas, px + 1, py, px + 3, py + 2);
                cline(canvas, px + 3, py + 2, px + 5, py - 1);
                cline(canvas, px + 5, py - 1, px + 7, py + 2);
                cline(canvas, px + 7, py + 2, px + 9, py);
                cline(canvas, px + 9, py, px + 9, py + 3);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                cdisc(canvas, px + 3, py + 6, 1);
                cdisc(canvas, px + 7, py + 6, 1);
                sys::canvas_set_color(canvas, sys::ColorBlack);
            }
            5 => {
                // ninja: белая повязка с глазами и хвостами
                cbox(canvas, px, py, 10, 10);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                cbox(canvas, px, py + 2, 10, 3);
                sys::canvas_set_color(canvas, sys::ColorBlack);
                cdisc(canvas, px + 3, py + 3, 1);
                cdisc(canvas, px + 7, py + 3, 1);
                cline(canvas, px + 9, py + 2, px + 11, py);
                cline(canvas, px + 9, py + 3, px + 11, py + 4);
            }
            6 => {
                // alien: большая голова-диск, огромные глаза
                cdisc(canvas, px + 5, py + 5, 5);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                cdisc(canvas, px + 3, py + 4, 2);
                cdisc(canvas, px + 7, py + 4, 2);
                sys::canvas_set_color(canvas, sys::ColorBlack);
                cdisc(canvas, px + 3, py + 4, 1);
                cdisc(canvas, px + 7, py + 4, 1);
            }
            7 => {
                // cat: уши, глаза, усы
                cbox(canvas, px + 1, py + 2, 8, 8);
                cline(canvas, px + 1, py + 2, px + 1, py);
                cline(canvas, px + 1, py, px + 3, py + 2);
                cline(canvas, px + 8, py + 2, px + 8, py);
                cline(canvas, px + 8, py, px + 6, py + 2);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                cdisc(canvas, px + 3, py + 5, 1);
                cdisc(canvas, px + 7, py + 5, 1);
                sys::canvas_set_color(canvas, sys::ColorBlack);
                cline(canvas, px - 1, py + 6, px + 1, py + 6);
                cline(canvas, px + 9, py + 6, px + 11, py + 6);
            }
            8 => {
                // skull: контур, большие глазницы, зубы
                cframe(canvas, px, py, 10, 9);
                cbox(canvas, px + 1, py + 2, 3, 3);
                cbox(canvas, px + 6, py + 2, 3, 3);
                cline(canvas, px + 3, py + 7, px + 3, py + 8);
                cline(canvas, px + 5, py + 7, px + 5, py + 8);
                cline(canvas, px + 7, py + 7, px + 7, py + 8);
            }
            9 => {
                // ufo: тарелка + купол + огоньки
                cbox(canvas, px - 1, py + 5, 12, 3);
                cdisc(canvas, px + 5, py + 4, 3);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                cdisc(canvas, px + 5, py + 4, 1);
                cdot(canvas, px + 1, py + 6);
                cdot(canvas, px + 5, py + 6);
                cdot(canvas, px + 9, py + 6);
                sys::canvas_set_color(canvas, sys::ColorBlack);
            }
            _ => {
                // classic
                cbox(canvas, px, py, 10, 10);
                sys::canvas_set_color(canvas, sys::ColorWhite);
                cdisc(canvas, px + 3, py + 3, 1);
                cdisc(canvas, px + 6, py + 3, 1);
                sys::canvas_set_color(canvas, sys::ColorBlack);
            }
        }
    }
}

/// Враг: мохнатый монстр с рогами. x,y = центр. Броня — лобовая пластина.
pub unsafe fn enemy(canvas: *mut sys::Canvas, x: i32, y: i32, armored: bool) {
    unsafe {
        cbox(canvas, x - 6, y - 4, 12, 10);
        cline(canvas, x - 6, y - 4, x - 8, y - 7);
        cline(canvas, x - 8, y - 7, x - 4, y - 7);
        cline(canvas, x + 6, y - 4, x + 8, y - 7);
        cline(canvas, x + 8, y - 7, x + 4, y - 7);
        sys::canvas_set_color(canvas, sys::ColorWhite);
        cbox(canvas, x - 4, y - 2, 2, 2);
        cbox(canvas, x + 2, y - 2, 2, 2);
        cline(canvas, x - 3, y + 3, x + 3, y + 3);
        sys::canvas_set_color(canvas, sys::ColorBlack);
        if armored {
            // лобовая пластина с заклепками поверх всего
            sys::canvas_set_color(canvas, sys::ColorWhite);
            cbox(canvas, x - 5, y - 3, 10, 4);
            sys::canvas_set_color(canvas, sys::ColorBlack);
            cframe(canvas, x - 5, y - 3, 10, 4);
            cdot(canvas, x - 3, y - 1);
            cdot(canvas, x + 3, y - 1);
        }
    }
}

/// Пружина на платформе: x,y = левый верх платформы. Зона x+4..x+16.
pub unsafe fn spring(canvas: *mut sys::Canvas, x: i32, y: i32) {
    unsafe {
        cbox(canvas, x + 7, y - 3, 6, 2);
        cline(canvas, x + 8, y - 1, x + 12, y - 2);
    }
}

pub unsafe fn draw(canvas: *mut sys::Canvas, snap: &Snapshot) {
    unsafe {
        sys::canvas_clear(canvas);

        match snap.scene {
            SCENE_MENU => draw_menu(canvas, snap),
            SCENE_PLAYING => draw_game(canvas, snap),
            SCENE_GAME_OVER => draw_game_over(canvas, snap),
            SCENE_SHOP => draw_shop(canvas, snap),
            SCENE_PAUSE => draw_pause(canvas, snap),
            _ => draw_settings(canvas, snap),
        }
    }
}

// ---------- меню ----------
// бюджет: лого y6..20, баланс y30, талисман y34..56, пункты y72/86/100, футер y122
unsafe fn draw_menu(canvas: *mut sys::Canvas, snap: &Snapshot) {
    unsafe {
        logo(canvas);

        sys::canvas_set_font(canvas, sys::FontSecondary);
        stats_centered(canvas, snap.high_score, snap.coins_total, 32);

        // ---- правая часть: честная камерная модель игры.
        // Мир скроллится вниз ТОЛЬКО на подъеме, на падении заморожен.
        // Цикл 64 кадра: 32 вверх / 32 вниз. Шаг плиток 24px — в окне
        // всегда ровно две. Плитки тонкие (2px). Окно y44..92 — от строки
        // монеток до строки skins, ничего ниже и выше. ----
        let anim = snap.anim as i32;
        let cycle = anim / 64;
        let ph = anim % 64;
        // скролл: на подъеме 24px за 32 кадра, на падении заморожен
        let scroll = cycle * 24 + (ph.min(32) * 3) / 4;
        for k in 0..3i32 {
            let py = 34 + ((k * 24 + scroll) % 72);
            if py < 38 || py > 86 {
                continue;
            }
            cbox(canvas, 43, py, 20, 2);
        }
        // джампер: касание плитки в конце цикла (ноги на y=82),
        // плюс легкий свинг влево-вправо (треугольная волна +-4px)
        let feet = if ph < 32 {
            82 - (10 * ph) / 32 // подъем 82 -> 72
        } else {
            let q = ph - 32;
            72 + (10 * q * q) / 1024 // падение 72 -> 82
        };
        let st = anim % 128;
        let sway = if st < 64 { st / 8 - 4 } else { 12 - st / 8 }; // -4..+4
        player(canvas, 48 + sway, feet - 10, snap.skin_selected);

        // ---- пункты меню: левая колонка с иконками ----
        for (i, item) in MENU_ITEMS.iter().enumerate() {
            let y = 72 + (i as i32) * 14;
            let ptr = item.as_ptr() as *const core::ffi::c_char;
            if snap.menu_cursor as usize == i {
                let fw = 13 + cw(canvas, ptr) + 4;
                cframe(canvas, 0, y - 8, fw, 13);
            }
            // иконка 8x8 примерно в x4..12
            let iy = y - 7;
            match i {
                0 => {
                    // play: треугольник
                    cline(canvas, 4, iy, 4, iy + 7);
                    cline(canvas, 4, iy, 9, iy + 3);
                    cline(canvas, 4, iy + 7, 9, iy + 3);
                }
                1 => {
                    // skins: маечка
                    cline(canvas, 4, iy + 1, 3, iy + 3);
                    cline(canvas, 4, iy + 1, 5, iy);
                    cline(canvas, 5, iy, 7, iy);
                    cline(canvas, 7, iy, 8, iy + 1);
                    cline(canvas, 8, iy + 1, 9, iy + 3);
                    cline(canvas, 3, iy + 3, 4, iy + 4);
                    cline(canvas, 9, iy + 3, 8, iy + 4);
                    cline(canvas, 4, iy + 4, 4, iy + 7);
                    cline(canvas, 8, iy + 4, 8, iy + 7);
                    cline(canvas, 4, iy + 7, 8, iy + 7);
                }
                _ => {
                    // settings: шестеренка — круг + спицы
                    cdisc(canvas, 6, iy + 4, 2);
                    cline(canvas, 6, iy, 6, iy + 1);
                    cline(canvas, 6, iy + 7, 6, iy + 8);
                    cline(canvas, 2, iy + 4, 3, iy + 4);
                    cline(canvas, 9, iy + 4, 10, iy + 4);
                }
            }
            sys::canvas_draw_str(canvas, 13, y, ptr);
        }

        centered(canvas, c"made by kolo".as_ptr(), 122);
    }
}

// ---------- игра ----------
// HUD: счет слева x2, монетки справа; ничего не пересекается
unsafe fn draw_game(canvas: *mut sys::Canvas, snap: &Snapshot) {
    unsafe {
        for i in 0..snap.platform_count {
            let (x, y, kind, has_spring, has_coin) = snap.platforms[i];
            if y < -8.0 || y > 136.0 || x < -32.0 || x > 96.0 {
                continue;
            }
            let (xi, yi) = (x as i32, y as i32);
            match kind {
                0 => {
                    cbox(canvas, xi, yi, 20, 2);
                }
                1 => {
                    cframe(canvas, xi, yi, 20, 4);
                    cdot(canvas, xi + 10, yi + 2);
                }
                2 => {
                    cframe(canvas, xi, yi, 20, 4);
                    cline(canvas, xi + 6, yi, xi + 10, yi + 3);
                    cline(canvas, xi + 10, yi + 3, xi + 14, yi);
                }
                _ => {
                    cbox(canvas, xi, yi, 8, 3);
                    cbox(canvas, xi + 12, yi + 2, 8, 3);
                }
            }
            if has_spring {
                spring(canvas, xi, yi);
            }
            if has_coin {
                coin(canvas, xi + 10, yi - 9);
            }
        }

        for i in 0..snap.enemy_count {
            let (x, y, armored) = snap.enemies[i];
            if y > -16.0 && y < 144.0 {
                enemy(canvas, x as i32, y as i32, armored);
            }
        }

        // пули — короткие вертикальные штрихи
        for i in 0..snap.bullet_count {
            let (x, y) = snap.bullets[i];
            if y > -4.0 && y < 132.0 {
                cbox(canvas, x as i32 - 1, y as i32 - 4, 3, 5);
            }
        }

        player(canvas, snap.player_x as i32 - 5, snap.player_y as i32, snap.skin_selected);

        // HUD
        sys::canvas_set_font(canvas, sys::FontSecondary);
        let mut buf = [0u8; 12];
        crate::fmt_u32(snap.score, &mut buf);
        sys::canvas_draw_str(canvas, 2, 9, buf.as_ptr() as *const core::ffi::c_char);
        crate::fmt_u32(snap.run_coins, &mut buf);
        let ptr = buf.as_ptr() as *const core::ffi::c_char;
        let nw = cw(canvas, ptr);
        right_aligned(canvas, ptr, 9, 62);
        coin(canvas, 62 - nw - 5, 4);
    }
}

/// Центрированная группа "label: N" одной строкой.
unsafe fn labeled_num_centered(canvas: *mut sys::Canvas, label: *const core::ffi::c_char, num: u32, y: i32) {
    unsafe {
        let mut buf = [0u8; 12];
        crate::fmt_u32(num, &mut buf);
        let np = buf.as_ptr() as *const core::ffi::c_char;
        let lw = cw(canvas, label);
        let nw = cw(canvas, np);
        let x0 = (W - lw - nw) / 2;
        sys::canvas_draw_str(canvas, x0, y, label);
        sys::canvas_draw_str(canvas, x0 + lw, y, np);
    }
}

// ---------- game over ----------
// бюджет: баннер y8..20, score y40, coins y58, рекорд y74, best y96, хинты y110/121
unsafe fn draw_game_over(canvas: *mut sys::Canvas, snap: &Snapshot) {
    unsafe {
        banner(canvas, c"game over".as_ptr(), 8);

        sys::canvas_set_font(canvas, sys::FontPrimary);
        labeled_num_centered(canvas, c"score: ".as_ptr(), snap.score, 40);

        sys::canvas_set_font(canvas, sys::FontSecondary);
        labeled_num_centered(canvas, c"coins: ".as_ptr(), snap.run_coins, 58);

        if snap.new_record && (snap.anim & 0x10) != 0 {
            centered(canvas, c"NEW RECORD!".as_ptr(), 74);
        }

        // лучший результат внизу, над строкой retry
        labeled_num_centered(canvas, c"best: ".as_ptr(), snap.high_score, 96);

        centered(canvas, c"ok - retry".as_ptr(), 110);
        centered(canvas, c"back - menu".as_ptr(), 121);
    }
}


// ---------- пауза ----------
// бюджет: баннер y30..42, пункты y60/76/92, хинт y120
const PAUSE_ITEMS: [&[u8]; 3] = [b"continue\0", b"main menu\0", b"exit\0"];

unsafe fn draw_pause(canvas: *mut sys::Canvas, snap: &Snapshot) {
    unsafe {
        banner(canvas, c"paused".as_ptr(), 16);

        sys::canvas_set_font(canvas, sys::FontSecondary);
        // счет текущего забега с подписью
        let mut buf = [0u8; 12];
        crate::fmt_u32(snap.score, &mut buf);
        let lp = c"score: ".as_ptr();
        let np = buf.as_ptr() as *const core::ffi::c_char;
        let lw = cw(canvas, lp);
        let nw2 = cw(canvas, np);
        let x0 = (W - lw - nw2) / 2;
        sys::canvas_draw_str(canvas, x0, 50, lp);
        sys::canvas_draw_str(canvas, x0 + lw, 50, np);

        for (i, item) in PAUSE_ITEMS.iter().enumerate() {
            let y = 66 + (i as i32) * 14;
            let ptr = item.as_ptr() as *const core::ffi::c_char;
            let w = cw(canvas, ptr);
            let x = (W - w) / 2;
            if snap.menu_cursor as usize == i {
                cframe(canvas, x - 5, y - 8, w + 10, 13);
            }
            sys::canvas_draw_str(canvas, x, y, ptr);
        }
    }
}

// ---------- магазин ----------
// бюджет: баннер y4..16, баланс y28, строки top 36/54/72/90/108 высотой 16
unsafe fn draw_shop(canvas: *mut sys::Canvas, snap: &Snapshot) {
    unsafe {
        banner(canvas, c"skins".as_ptr(), 4);

        sys::canvas_set_font(canvas, sys::FontSecondary);
        coin_count_centered(canvas, snap.coins_total, 28);

        let mut buf = [0u8; 12];
        // верхняя — чуть выше первой строки (top=34)
        if snap.shop_scroll > 0 {
            cline(canvas, 56, 31, 58, 28);
            cline(canvas, 58, 28, 60, 31);
        }
        // нижняя — чуть ниже последней видимой строки (низ ~122)
        if snap.shop_scroll + SHOP_VISIBLE < SKIN_COUNT as i32 {
            cline(canvas, 56, 124, 58, 127);
            cline(canvas, 58, 127, 60, 124);
        }
        for vi in 0..SHOP_VISIBLE {
            let i = (snap.shop_scroll + vi) as u8;
            if i >= SKIN_COUNT {
                break;
            }
            let top = 34 + vi * 18;
            let base = top + 12;
            let selected = snap.menu_cursor == i;

            // выделение — рамка, без инверсии (иначе превью сливается)
            if selected {
                cframe(canvas, 1, top, 62, 16);
            }

            player(canvas, 4, top + 3, i);

            let nptr = SKIN_NAMES[i as usize].as_ptr() as *const core::ffi::c_char;
            sys::canvas_draw_str(canvas, 17, base, nptr);

            let owned = snap.skin_owned & (1 << i) != 0;
            let in_use = snap.skin_selected == i;
            if in_use {
                right_aligned(canvas, c"use".as_ptr(), base, 60);
            } else if owned {
                right_aligned(canvas, c"own".as_ptr(), base, 60);
            } else {
                crate::fmt_u32(SKIN_PRICES[i as usize], &mut buf);
                right_aligned(canvas, buf.as_ptr() as *const core::ffi::c_char, base, 60);
            }
        }
    }
}

// ---------- настройки ----------
// бюджет: баннер y4..16, пункты y40/60, хинты y108/120
unsafe fn draw_settings(canvas: *mut sys::Canvas, snap: &Snapshot) {
    unsafe {
        banner(canvas, c"settings".as_ptr(), 4);

        sys::canvas_set_font(canvas, sys::FontSecondary);
        let items: [(&[u8], bool); 2] = [(b"sound\0", snap.sound_on), (b"vibro\0", snap.vibro_on)];
        for (i, (name, on)) in items.iter().enumerate() {
            let y = 40 + i as i32 * 20;
            let nptr = name.as_ptr() as *const core::ffi::c_char;
            if snap.menu_cursor as usize == i {
                sys::canvas_draw_str(canvas, 6, y, c">".as_ptr());
            }
            sys::canvas_draw_str(canvas, 14, y, nptr);
            // чекбокс: рамка + заливка если вкл
            cframe(canvas, 51, y - 7, 9, 9);
            if *on {
                cbox(canvas, 53, y - 5, 5, 5);
            }
        }

        centered(canvas, c"ok - toggle".as_ptr(), 108);
        centered(canvas, c"back - menu".as_ptr(), 120);
    }
}
