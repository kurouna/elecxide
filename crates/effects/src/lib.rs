//! カーソルの点滅と、カーソルに付いて動く演出。画面も時計も知らず、渡された時刻から図形を作る。
//!
//! 入口は [`Stage`]。`show` で今の見え方を渡し、`shapes` で描くものを受け取り、`next` が次に起こす時を答える。

mod caret;
mod cyber_trace;
mod dice;
pub mod elenyan;
mod elenyan_art;
mod light_particle;
mod shape;
mod stage;

use style::Color;

use dice::Dice;

pub use shape::{Area, Point, Shape};
pub use stage::{Caret, Next, Seen, Stage};

/// 演出が動く場所。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub pane: Area,
    pub line_height: f32,
    pub background: Color,
}

/// カーソルに付いて動く演出。位置はすべて画面の座標。
trait Effect: std::fmt::Debug {
    /// カーソルが動いた。
    fn moved(&mut self, scene: &Scene, from: Point, to: Point, dice: &mut Dice);

    /// 本文が画面の上でずれた。出ているものも一緒にずらす。
    fn scrolled(&mut self, by: Point);

    /// 60 分の 1 秒を単位に、時間を進める。
    fn tick(&mut self, scene: &Scene, ticks: u32) -> Next;

    fn shapes(&self, scene: &Scene, out: &mut Vec<Shape>);
}

type Make = fn(Point) -> Box<dyn Effect>;

/// 設定に書く名前と、作り方。作るときに、今のカーソルの位置を渡す。
const EFFECTS: &[(&str, Make)] = &[
    ("Light Particle", |_| Box::<light_particle::LightParticle>::default()),
    ("Cyber Trace", |_| Box::<cyber_trace::CyberTrace>::default()),
    ("Elenyan", |at| Box::new(elenyan::Elenyan::new(at))),
];

/// 演出を出さないことを表す名前。
pub const OFF: &str = "off";

/// 選べる名前。`OFF` から始まる。
pub fn names() -> impl Iterator<Item = &'static str> {
    std::iter::once(OFF).chain(EFFECTS.iter().map(|(name, _)| *name))
}
