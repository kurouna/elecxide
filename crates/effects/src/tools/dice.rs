//! 演出の散らばり。種が同じなら同じ並びになるので、試験で確かめられる。

/// xorshift64。
#[derive(Clone, Debug)]
pub(crate) struct Dice(u64);

impl Default for Dice {
    fn default() -> Self {
        Self(0x9E37_79B9_7F4A_7C15)
    }
}

impl Dice {
    /// 0 以上 1 未満。
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn between(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.roll()
    }

    /// 0 を真ん中に、幅 `width` で散らす。
    pub fn around(&mut self, width: f32) -> f32 {
        self.between(-width / 2., width / 2.)
    }

    pub fn angle(&mut self) -> f32 {
        self.between(0., std::f32::consts::TAU)
    }

    pub fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[(self.roll() * all.len() as f32) as usize]
    }
}
