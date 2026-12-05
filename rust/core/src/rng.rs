//! Детерминированный PRNG (xorshift32) — одинаковые сиды дают
//! одинаковые миры на хосте и на железе, тесты воспроизводимы.

#[derive(Clone, Copy)]
pub struct Xorshift32 {
    state: u32,
}

impl Xorshift32 {
    pub fn new(seed: u32) -> Self {
        // нулевой сид недопустим для xorshift — перемешиваем
        Self { state: if seed == 0 { 0x9E37_79B9 } else { seed } }
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// f32 в [0, 1)
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }

    /// f32 в [min, max)
    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + self.next_f32() * (max - min)
    }

    /// u32 в [0, n)
    pub fn below(&mut self, n: u32) -> u32 {
        self.next_u32() % n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic() {
        let mut a = Xorshift32::new(42);
        let mut b = Xorshift32::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
    }

    #[test]
    fn range_bounds() {
        let mut r = Xorshift32::new(7);
        for _ in 0..1000 {
            let v = r.range_f32(3.0, 5.0);
            assert!(v >= 3.0 && v < 5.0);
        }
    }

    #[test]
    fn zero_seed_ok() {
        let mut r = Xorshift32::new(0);
        assert_ne!(r.next_u32(), 0);
    }
}
