//! ホイールの量を、段の数え方に直す。

/// 量を貯めて、1 行の分が貯まるごとに 1 段とする。
///
/// タッチパッドと細かく回るホイールは、1 行に満たない量を何十回も知らせる。1 度の知らせで 1 段とすると、
/// 少し撫でただけで端まで変わる。
#[derive(Clone, Copy, Debug, Default)]
pub struct Notches(f32);

impl Notches {
    /// `rows` 行の分だけ回した。変える向きを返す。ふつうのホイールは 1 目盛りで何行も送るので、1 度には 1 段まで。
    pub fn turn(&mut self, rows: f32) -> i32 {
        if !rows.is_finite() {
            return 0;
        }
        // 逆に回したら、すぐに応える
        let before = if self.0 * rows < 0. { 0. } else { self.0 };
        let sum = before + rows;
        self.0 = sum.fract();
        if sum.abs() < 1. { 0 } else { sum.signum() as i32 }
    }

    /// 続きではなくなった。
    pub fn rest(&mut self) {
        self.0 = 0.;
    }
}
