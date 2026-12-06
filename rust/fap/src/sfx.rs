//! Звук (спикер) и вибро. Неблокирующие: тон запускается, остановка по расписанию.

use flipperzero_sys as sys;

pub struct Sfx {
    pub enabled: bool,
    speaker_mine: bool,
    /// тик (мс), до которого играть текущий тон
    tone_until: u32,
    vibro_until: u32,
}

impl Sfx {
    pub fn new() -> Self {
        let mine = unsafe { sys::furi_hal_speaker_acquire(100) };
        Self { enabled: true, speaker_mine: mine, tone_until: 0, vibro_until: 0 }
    }

    fn now() -> u32 {
        unsafe { sys::furi_get_tick() }
    }

    /// Короткий тон: частота, длительность мс.
    pub fn beep(&mut self, freq: f32, ms: u32) {
        if !self.speaker_mine || !self.enabled {
            return;
        }
        unsafe {
            sys::furi_hal_speaker_start(freq, 0.6);
            self.tone_until = Self::now() + ms;
        }
    }

    pub fn vibro(&mut self, ms: u32) {
        unsafe {
            sys::furi_hal_vibro_on(true);
            self.vibro_until = Self::now() + ms;
        }
    }

    /// Вызывать каждый кадр: останавливает истекшие тон/вибро.
    pub fn tick(&mut self) {
        let t = Self::now();
        if self.tone_until != 0 && t >= self.tone_until {
            unsafe {
                sys::furi_hal_speaker_stop();
            }
            self.tone_until = 0;
        }
        if self.vibro_until != 0 && t >= self.vibro_until {
            unsafe {
                sys::furi_hal_vibro_on(false);
            }
            self.vibro_until = 0;
        }
    }

    pub fn release(&mut self) {
        self.tick();
        if self.speaker_mine {
            unsafe {
                sys::furi_hal_speaker_stop();
                sys::furi_hal_speaker_release();
            }
            self.speaker_mine = false;
        }
    }
}
