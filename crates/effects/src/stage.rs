//! カーソルと演出を、画面の移り変わりに合わせて動かす。

use std::time::Duration;

use constants::effects::TICK;

use crate::caret::{Blink, Glide};
use crate::dice::Dice;
use crate::shape::{Point, Shape};
use crate::{EFFECTS, Effect, Scene};

/// 次に描き直す時。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// 次のコマで。
    Frame,
    After(Duration),
    /// 何か変わるまで描き直さない。
    Stop,
}

impl Next {
    /// 早いほう。
    fn sooner(self, other: Self) -> Self {
        match (self, other) {
            (Self::Frame, _) | (_, Self::Frame) => Self::Frame,
            (Self::After(a), Self::After(b)) => Self::After(a.min(b)),
            (Self::Stop, next) | (next, Self::Stop) => next,
        }
    }
}

/// 今の見え方。位置は画面の座標で、カーソルは真ん中の点で表す。
#[derive(Clone, Copy, Debug)]
pub struct Seen<K> {
    /// 何を見ているか。変われば、続きではなく始めからにする。
    pub key: K,
    pub scene: Scene,
    /// 見えていなければ `None`。
    pub caret: Option<Point>,
    /// 前に見せたときから、本文が画面の上でずれた量。離れた所へ飛んだら、画面の外まで。
    pub shift: Point,
}

/// 描くカーソル。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub at: Point,
    pub is_on: bool,
}

#[derive(Debug)]
struct Running {
    effect: Box<dyn Effect>,
    /// ここまで進めた。
    now: Duration,
    next: Next,
}

/// `K` は、見ているものを区別する印。
#[derive(Debug)]
pub struct Stage<K> {
    seen: Option<Seen<K>>,
    /// 最後にカーソルがあった所。見えない間も、本文と一緒に動かす。
    place: Point,
    blink: Blink,
    glide: Glide,
    is_smooth: bool,
    chosen: String,
    running: Option<Running>,
    dice: Dice,
}

impl<K> Default for Stage<K> {
    fn default() -> Self {
        Self {
            seen: None,
            place: Point::default(),
            blink: Blink::default(),
            glide: Glide::default(),
            is_smooth: false,
            chosen: String::new(),
            running: None,
            dice: Dice::default(),
        }
    }
}

impl<K: PartialEq + Copy> Stage<K> {
    /// 演出の名前。知らない名前なら出さない。
    pub fn choose(&mut self, name: &str, is_smooth: bool) {
        self.is_smooth = is_smooth;
        if self.chosen != name {
            name.clone_into(&mut self.chosen);
            self.running = None;
        }
    }

    /// 使う人が何かした。カーソルが動かなくても、点いたところから始める。
    pub fn touch(&mut self, now: Duration) {
        self.blink.rewind(now);
    }

    /// 見え方が変わった。動かなくても呼んでよい。カーソルが動いたときだけ、点滅を始めからにする。
    pub fn show(&mut self, seen: Option<Seen<K>>, now: Duration) {
        self.advance(now);
        let look = |s: &Option<Seen<K>>| s.as_ref().map(|s| (s.key, s.caret));
        if look(&self.seen) != look(&seen) {
            self.blink.rewind(now);
        }
        let is_same = matches!((&self.seen, &seen), (Some(old), Some(new)) if old.key == new.key);
        let old = self.seen.as_ref().map(|old| (old.scene.pane, old.caret.is_some()));
        self.seen = seen;
        let Some(Seen { scene, caret, shift, .. }) = self.seen else {
            self.running = None;
            return;
        };
        if !is_same {
            self.running = None;
            self.place = caret.unwrap_or(self.place);
            self.rest();
        }
        if self.running.is_none()
            && caret.is_some()
            && let Some((_, make)) = EFFECTS.iter().find(|(name, _)| *name == self.chosen)
        {
            self.running = Some(Running { effect: make(self.place), now, next: Next::Frame });
        }
        if !is_same {
            return;
        }
        let before = self.place;
        let from = before + shift;
        self.place = caret.unwrap_or(from);
        let has_moved = (self.place - from).length() > MOVED;
        if let Some(running) = &mut self.running {
            running.effect.scrolled(shift);
            if has_moved {
                running.effect.moved(&scene, from, self.place, &mut self.dice);
                running.next = Next::Frame;
            }
        }
        match old {
            // 見えている所から滑らせる。端で打って本文が送られても、カーソルは画面の上で跳ねない。
            // ペインごと動いた分は、滑らせない
            Some((pane, true)) if has_moved => {
                let carried = Point::new(scene.pane.x - pane.x, scene.pane.y - pane.y);
                self.glide.push(before + carried - self.place, scene.line_height, now);
            }
            Some((_, true)) => {}
            _ => self.rest(),
        }
    }

    /// 滑っている途中でも、行き先に置く。もう描き直さないときに呼ぶ。
    pub fn rest(&mut self) {
        self.glide = Glide::default();
    }

    /// 演出を今の時刻まで進める。
    pub fn advance(&mut self, now: Duration) {
        let (Some(seen), Some(running)) = (&self.seen, &mut self.running) else { return };
        let ticks = now.saturating_sub(running.now).as_nanos() / TICK.as_nanos();
        let ticks = u32::try_from(ticks).unwrap_or(u32::MAX);
        if ticks > 0 {
            running.now += TICK.saturating_mul(ticks);
            running.next = running.effect.tick(&seen.scene, ticks);
        }
    }

    pub fn caret(&self, now: Duration) -> Option<Caret> {
        let Seen { scene, caret, .. } = self.seen.as_ref()?;
        let to = (*caret)?;
        let at = if self.is_smooth { in_sight(to + self.glide.offset(now), to, scene) } else { to };
        Some(Caret { at, is_on: self.blink.is_on(now) })
    }

    pub fn shapes(&self) -> Vec<Shape> {
        let mut shapes = Vec::new();
        if let (Some(seen), Some(running)) = (&self.seen, &self.running) {
            running.effect.shapes(&seen.scene, &mut shapes);
        }
        shapes
    }

    /// 次に `advance` を呼んで描き直す時。
    pub fn next(&self, now: Duration) -> Next {
        let Some(seen) = &self.seen else { return Next::Stop };
        let caret = match seen.caret {
            Some(_) if self.is_smooth && self.glide.is_moving(now) => Next::Frame,
            Some(_) => self.blink.next(now),
            None => Next::Stop,
        };
        caret.sooner(self.running.as_ref().map_or(Next::Stop, |r| r.next))
    }
}

/// これより小さなずれは、動いたと見なさない。
const MOVED: f32 = 0.5;

/// 行き過ぎて、ペインの外へ出ないようにする。行き先そのものは動かさない。
fn in_sight(at: Point, to: Point, scene: &Scene) -> Point {
    let (pane, half) = (scene.pane, scene.line_height / 2.);
    let (left, right) = (pane.x, pane.x + pane.width - half);
    let (top, bottom) = (pane.y + half, pane.y + pane.height - half);
    Point::new(at.x.max(left.min(to.x)).min(right.max(to.x)), at.y.max(top.min(to.y)).min(bottom.max(to.y)))
}
