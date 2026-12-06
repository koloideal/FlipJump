//! Сохранение: рекорд, монетки, настройки, скины.
//! Формат — строки "key value" в /ext/apps_data/FlipJump/save.txt

use core::ffi::CStr;
use flipperzero_sys as sys;

use crate::fmt_u32;

pub struct SaveData {
    pub high: u32,
    pub coins: u32,
    pub sound_on: bool,
    pub vibro_on: bool,
    pub skin: u8,
    /// битовая маска купленных скинов (бит 0 всегда установлен)
    pub owned: u32,
}

impl SaveData {
    pub fn default() -> Self {
        Self { high: 0, coins: 0, sound_on: true, vibro_on: true, skin: 0, owned: 1 }
    }
}

const SAVE_DIR: &CStr = c"/ext/apps_data/FlipJump";
const SAVE_PATH: &CStr = c"/ext/apps_data/FlipJump/save.txt";

pub fn load() -> SaveData {
    use flipperzero::io::Read;
    use flipperzero::storage::File;

    let mut d = SaveData::default();
    if let Ok(mut f) = File::open(flipperzero::path::Path::new(SAVE_PATH)) {
        let mut buf = [0u8; 128];
        if let Ok(n) = f.read(&mut buf) {
            let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
            for line in text.split('\n') {
                let mut parts = line.split(' ');
                let key = parts.next().unwrap_or("");
                let val = parts.next().unwrap_or("");
                match key {
                    "high" => d.high = val.parse().unwrap_or(0),
                    "coins" => d.coins = val.parse().unwrap_or(0),
                    "sound" => d.sound_on = val != "0",
                    "vibro" => d.vibro_on = val != "0",
                    "skin" => d.skin = val.parse().unwrap_or(0),
                    "owned" => d.owned = val.parse().unwrap_or(1u32) | 1,
                    _ => {}
                }
            }
        }
    }
    // миграция после битового бага владения: если выбранный скин
    // на самом деле не куплен — сброс на бесплатный
    if d.owned & (1 << d.skin) == 0 {
        d.skin = 0;
    }
    d
}

pub fn save(d: &SaveData) {
    use flipperzero::io::Write;
    use flipperzero::storage::File;

    unsafe {
        let storage = sys::furi_record_open(c"storage".as_ptr()) as *mut sys::Storage;
        sys::storage_common_mkdir(storage, SAVE_DIR.as_ptr());
        sys::furi_record_close(c"storage".as_ptr());
    }
    if let Ok(mut f) = File::create(flipperzero::path::Path::new(SAVE_PATH)) {
        // ручная сборка строк без аллокаций
        let mut out = [0u8; 96];
        let mut pos = 0usize;
        let push = |out: &mut [u8; 96], pos: &mut usize, s: &[u8]| {
            if *pos + s.len() <= out.len() {
                out[*pos..*pos + s.len()].copy_from_slice(s);
                *pos += s.len();
            }
        };
        let mut num = [0u8; 12];
        macro_rules! line {
            ($k:expr, $v:expr) => {{
                push(&mut out, &mut pos, $k);
                push(&mut out, &mut pos, b" ");
                fmt_u32($v as u32, &mut num);
                let len = num.iter().position(|&b| b == 0).unwrap_or(num.len());
                push(&mut out, &mut pos, &num[..len]);
                push(&mut out, &mut pos, b"\n");
            }};
        }
        line!(b"high", d.high);
        line!(b"coins", d.coins);
        line!(b"sound", d.sound_on as u32);
        line!(b"vibro", d.vibro_on as u32);
        line!(b"skin", d.skin as u32);
        line!(b"owned", d.owned as u32);
        let _ = f.write(&out[..pos]);
    }
}
