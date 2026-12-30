//! カーソルの点滅と、滑らかな移動。

use std::time::Duration;

use constants::effects::{BLINK_COUNT, BLINK_HALF, GLIDE};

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

/// 前の位置から今の位置へ、すばやく滑る。
#[derive(Debug, Default)]
pub(crate) struct Glide {
    from: Point,
    start: Duration,
}

impl Glide {
    pub fn begin(&mut self, from: Point, now: Duration) {
        (self.from, self.start) = (from, now);
    }

    pub fn shift(&mut self, by: Point) {
        self.from = self.from + by;
    }

    fn progress(&self, now: Duration) -> f32 {
        (now.saturating_sub(self.start).as_secs_f32() / GLIDE.as_secs_f32()).min(1.)
    }

    pub fn is_moving(&self, now: Duration) -> bool {
        self.progress(now) < 1.
    }

    pub fn at(&self, to: Point, now: Duration) -> Point {
        let rest = (1. - self.progress(now)).powi(3);
        to + (self.from - to) * rest
    }
}
