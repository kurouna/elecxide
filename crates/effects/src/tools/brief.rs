//! 動くたびに何かを出し、短い間に消える演出の枠。
//!
//! 種類ごとに決めるのは、何を出し ([`Kind::born`])、どう動き ([`Kind::step`])、どう見えるか ([`Kind::shapes`]) だけ。

use constants::effects::PARTICLES_MAX;

use crate::shape::{Point, Shape};
use crate::stage::Next;
use crate::tools::dice::Dice;
use crate::{Effect, Scene};

/// 続けて動いたと見なす間と、控えめにするまでの回数。
const REPEAT_TICKS: u32 = 6;
const REPEATS: u32 = 3;
/// 行の高さの何倍より長く動けば、跳んだと見なすか。
const JUMP: f32 = 2.2;
/// 溜まっても、どれもこれまでには消える。これより先は数えない。
const LONGEST: u32 = 600;

/// 動き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pace {
    /// 1 文字や 1 行。
    Step,
    /// 離れた所へ跳んだ。
    Jump,
    /// 押しっぱなしか、速く打っている。本文の邪魔にならないよう、控えめに出す。
    Held,
}

/// 大きさと色を決めるもの。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    /// 長さの単位。標準の大きさの文字で 1。
    pub unit: f32,
    /// 地が明るい。
    pub is_light: bool,
}

impl Look {
    fn of(scene: &Scene) -> Self {
        Self { unit: scene.unit(), is_light: scene.is_light() }
    }
}

/// 1 回の動き。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Move {
    pub from: Point,
    pub to: Point,
    pub pace: Pace,
    pub look: Look,
}

impl Move {
    pub fn by(&self) -> Point {
        self.to - self.from
    }

    /// 進んだ向き (ラジアン)。
    pub fn angle(&self) -> f32 {
        self.by().angle()
    }

    /// 道のりの上の点。0 が始め、1 が終わり。
    pub fn along(&self, t: f32) -> Point {
        self.from + self.by() * t
    }
}

/// 出したもの 1 つ。
#[derive(Debug)]
pub(crate) struct Item<K> {
    pub kind: K,
    pub at: Point,
    pub speed: Point,
    /// 見え始めるまでのコマ。
    wait: u32,
    pub age: u32,
    pub life: u32,
}

impl<K> Item<K> {
    pub fn new(kind: K, at: Point, life: f32) -> Self {
        Self { kind, at, speed: Point::default(), wait: 0, age: 0, life: life.max(1.) as u32 }
    }

    pub fn moving(mut self, speed: Point) -> Self {
        self.speed = speed;
        self
    }

    pub fn after(mut self, ticks: f32) -> Self {
        self.wait = ticks.max(0.) as u32;
        self
    }

    /// 生まれてから消えるまでを、0 から 1 で。
    pub fn passed(&self) -> f32 {
        self.age as f32 / self.life as f32
    }

    pub fn left(&self) -> f32 {
        1. - self.passed()
    }

    /// 速さを `by` 倍にする。
    pub fn slow(&mut self, by: f32) {
        self.speed = self.speed * by;
    }
}

/// 出ているもの。
#[derive(Debug)]
pub(crate) struct Crowd<K>(Vec<Item<K>>);

impl<K> Crowd<K> {
    pub fn add(&mut self, item: Item<K>) {
        // いっぱいなら、古いものから消す。今の動きの主役を、前の残りのために省かない
        if self.0.len() >= PARTICLES_MAX {
            self.0.remove(0);
        }
        self.0.push(item);
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, Item<K>> {
        self.0.iter_mut()
    }
}

pub(crate) trait Kind: std::fmt::Debug + Sized {
    /// カーソルが動いた。
    fn born(go: &Move, crowd: &mut Crowd<Self>, dice: &mut Dice);

    /// 1 コマ進める。速さの分は、枠が動かしておく。
    fn step(_: &mut Item<Self>, _: &Look) {}

    fn shapes(item: &Item<Self>, look: &Look, out: &mut Vec<Shape>);
}

#[derive(Debug)]
pub(crate) struct Brief<K> {
    crowd: Crowd<K>,
    /// 前に動いてからの長さと、続けて動いた回数。
    rested: u32,
    repeats: u32,
}

impl<K> Default for Brief<K> {
    fn default() -> Self {
        Self { crowd: Crowd(Vec::new()), rested: u32::MAX, repeats: 0 }
    }
}

impl<K: Kind> Effect for Brief<K> {
    fn moved(&mut self, scene: &Scene, from: Point, to: Point, dice: &mut Dice) {
        self.repeats = if self.rested <= REPEAT_TICKS { self.repeats + 1 } else { 0 };
        self.rested = 0;
        let pace = match (to - from).length() {
            _ if self.repeats >= REPEATS => Pace::Held,
            length if length > scene.line_height * JUMP => Pace::Jump,
            _ => Pace::Step,
        };
        K::born(&Move { from, to, pace, look: Look::of(scene) }, &mut self.crowd, dice);
    }

    fn scrolled(&mut self, by: Point) {
        self.crowd.iter_mut().for_each(|item| item.at = item.at + by);
    }

    fn tick(&mut self, scene: &Scene, ticks: u32) -> Next {
        self.rested = self.rested.saturating_add(ticks);
        let look = Look::of(scene);
        for _ in 0..ticks.min(LONGEST) {
            for item in self.crowd.iter_mut() {
                if item.wait > 0 {
                    item.wait -= 1;
                    continue;
                }
                item.age += 1;
                item.at = item.at + item.speed;
                K::step(item, &look);
            }
            self.crowd.0.retain(|item| item.age < item.life);
            if self.crowd.0.is_empty() {
                return Next::Stop;
            }
        }
        Next::Frame
    }

    fn shapes(&self, scene: &Scene, out: &mut Vec<Shape>) {
        let look = Look::of(scene);
        for item in self.crowd.0.iter().filter(|item| item.wait == 0) {
            K::shapes(item, &look, out);
        }
    }
}
