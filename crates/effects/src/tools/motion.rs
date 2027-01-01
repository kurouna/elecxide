//! 動きと色の、どの演出にも通じる式。

use constants::effects::{DOZE_AFTER, TICK};
use style::Color;

use crate::shape::Point;

/// 猫が、止まってから眠るまでのコマ。
pub(crate) const DOZE_TICKS: u32 = (DOZE_AFTER.as_nanos() / TICK.as_nanos()) as u32;

/// 速く出て、ゆっくり着く。
pub(crate) fn eased(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// 少し行き過ぎて戻る。
pub(crate) fn sprung(t: f32) -> f32 {
    const PAST: f32 = 1.9;
    let rest = t.clamp(0., 1.) - 1.;
    1. + (PAST + 1.) * rest.powi(3) + PAST * rest * rest
}

/// `from` で 0、`to` で 1。
pub(crate) fn between(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0., 1.)
}

/// 出て、留まり、消える。`t` が `full` まで濃くなり、`fade` から薄くなる。
pub(crate) fn shown(t: f32, full: f32, fade: f32) -> f32 {
    between(t, 0., full.max(f32::EPSILON)) * (1. - between(t, fade, 1.))
}

/// その所と時の風。湧き出しの無い流れなので、粒が 1 か所に集まらず、渦を巻いて流れる。
pub(crate) fn breeze(at: Point, time: f32) -> Point {
    let (x, y) = (at.x * 0.021, at.y * 0.027);
    // 流れの関数 sin(x + t) cos(1.3 y - t) + sin(2.1 x + 1.7 y + 1.6 t) / 2 を、横と縦に微分したもの
    let (a, b, c) = (x + time, 1.3 * y - time, 2.1 * x + 1.7 * y + 1.6 * time);
    let across = a.cos() * b.cos() + 1.05 * c.cos();
    let down = -1.3 * a.sin() * b.sin() + 0.85 * c.cos();
    Point::new(down, -across)
}

/// 暗い地と明るい地での色。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tone(pub u32, pub u32);

impl Tone {
    pub fn on(self, is_light: bool) -> Color {
        Color(if is_light { self.1 } else { self.0 })
    }
}

/// `a` から `b` へ、`t` だけ寄せた色。濃さは `a` のまま。
pub(crate) fn mixed(a: Color, b: Color, t: f32) -> Color {
    a.under(b.faded(t))
}

/// 虹の色。`hue` は度。
pub(crate) fn spectrum(hue: f32, is_light: bool) -> Color {
    let (strength, light) = if is_light { (0.42, 0.45) } else { (0.34, 0.66) };
    let part = |from: f32| {
        let k = (from + hue.rem_euclid(360.) / 30.) % 12.;
        let value = light - strength * (k - 3.).min(9. - k).clamp(-1., 1.);
        (value.clamp(0., 1.) * 255.).round() as u32
    };
    Color(part(0.) << 24 | part(8.) << 16 | part(4.) << 8 | 0xFF)
}

/// 燃えているものの色。`heat` は 1 がいちばん熱い。
pub(crate) fn burning(heat: f32, is_light: bool) -> Color {
    const COLORS: [Tone; 5] = [
        Tone(0x5a10_0cff, 0x7a1a_10ff),
        Tone(0xd823_0cff, 0xc41c_0cff),
        Tone(0xff6a_10ff, 0xee52_00ff),
        Tone(0xffc2_3cff, 0xff9a_08ff),
        Tone(0xfff6_d6ff, 0xffd8_60ff),
    ];
    let at = heat.clamp(0., 1.) * (COLORS.len() - 1) as f32;
    let n = (at as usize).min(COLORS.len() - 2);
    mixed(COLORS[n].on(is_light), COLORS[n + 1].on(is_light), at - n as f32)
}
