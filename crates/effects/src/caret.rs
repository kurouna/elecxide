//! カーソルの点滅と、滑らかな移動。

use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

use constants::effects::{BLINK_COUNT, BLINK_HALF, GLIDE, GLIDE_DAMPING, GLIDE_DAMPING_FAR};

use crate::shape::Point;
use crate::stage::Next;

/// 点いた状態から始め、`BLINK_COUNT` 回またたいたら、点いたまま止まる。
#[derive(Debug, Default)]
pub(crate) struct Blink {
    since: Duration,
}

impl Blink {
    pub fn rewind(&mut self, now: Duration) {
        self.since = now;
    }

    /// 点滅を半分ずつ数えた番号。止まっていれば `None`。
    fn half(&self, now: Duration) -> Option<u32> {
        let passed = now.saturating_sub(self.since).as_nanos() / BLINK_HALF.as_nanos();
        u32::try_from(passed).ok().filter(|n| *n < BLINK_COUNT * 2)
    }

    pub fn is_on(&self, now: Duration) -> bool {
        self.half(now).is_none_or(|n| n % 2 == 0)
    }

    pub fn next(&self, now: Duration) -> Next {
        match self.half(now) {
            Some(n) => Next::After((self.since + BLINK_HALF * (n + 1)).saturating_sub(now)),
            None => Next::Stop,
        }
    }
}

/// 行き先から見た、カーソルのずれ。すばやく縮み、少し行き過ぎて戻る。
///
/// 行き先が変わったら、今のずれに足して始めからにする。勢いまで引き継ぐと、キーを押し続けたときの速さのむらが大きくなる。
#[derive(Debug, Default)]
pub(crate) struct Glide {
    /// `since` でのずれ。
    offset: Point,
    since: Duration,
    /// 1 秒に縮む速さ。
    decay: f32,
    /// 見て分かるずれが無くなる時。
    end: Duration,
}

/// 1 秒に回る角度。4 分の 1 回ると、行き先に届く。
fn turn() -> f32 {
    FRAC_PI_2 / GLIDE.as_secs_f32()
}

impl Glide {
    /// 行き先が変わり、ずれが `by` だけ増えた。`line` は行の高さ。
    pub fn push(&mut self, by: Point, line: f32, now: Duration) {
        self.offset = self.offset(now) + by;
        let far = self.offset.length();
        let lines = (far / line.max(1.)).max(1.);
        self.decay = turn() * GLIDE_DAMPING.max(GLIDE_DAMPING_FAR * lines.ln());
        let rest = (far / SEEN).max(1.).ln() / self.decay;
        (self.since, self.end) = (now, now + Duration::try_from_secs_f32(rest).unwrap_or_default());
    }

    pub fn is_moving(&self, now: Duration) -> bool {
        now < self.end
    }

    pub fn offset(&self, now: Duration) -> Point {
        if !self.is_moving(now) {
            return Point::default();
        }
        let passed = now.saturating_sub(self.since).as_secs_f32();
        self.offset * ((turn() * passed).cos() * (-self.decay * passed).exp())
    }
}

/// これより小さなずれは、見て分からない。
const SEEN: f32 = 0.25;
