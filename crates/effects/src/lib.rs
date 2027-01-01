//! カーソルの点滅と、カーソルに付いて動く演出。画面も時計も知らず、渡された時刻から図形を作る。
//!
//! 入口は [`Stage`]。`show` で今の見え方を渡し、`shapes` で描くものを受け取り、`next` が次に起こす時を答える。

mod caret;
pub mod kinds;
mod shape;
mod stage;
mod tools;

use constants::effects::{LIGHT_BACKGROUND, LINE_HEIGHT};
use style::Color;

use tools::brief::{Brief, Kind};
use tools::dice::Dice;

pub use shape::{Area, Point, Shape};
pub use stage::{Caret, Choice, Next, Seen, Stage};

/// 演出が動く場所。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub pane: Area,
    pub line_height: f32,
    pub background: Color,
}

impl Scene {
    /// 長さの単位。行の高さが [`LINE_HEIGHT`] なら 1。
    ///
    /// 0 にはならない。これで割るものや、升目の大きさにするものがある。
    fn unit(&self) -> f32 {
        self.line_height.max(1.) / LINE_HEIGHT
    }

    fn is_light(&self) -> bool {
        self.background.luminance() > LIGHT_BACKGROUND
    }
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

/// 演出を始めるときの様子。
#[derive(Clone, Copy, Debug)]
struct Start {
    scene: Scene,
    /// 今のカーソルの位置。
    at: Point,
    /// エレニャンの種類 ([`CATS`] まで)。
    cat: usize,
}

type Make = fn(Start) -> Box<dyn Effect>;

/// 動くたびに何かを出して、消えるもの。
fn brief<K: Kind + 'static>(_: Start) -> Box<dyn Effect> {
    Box::<Brief<K>>::default()
}

/// 設定に書く名前と、作り方。差し替えるときは、そのモジュールだけを直す。足すときは、ここと `kinds/mod.rs` にも 1 行ずつ。
const EFFECTS: &[(&str, Make)] = &[
    ("Light Particle", brief::<kinds::light_particle::LightParticle>),
    ("Cyber Trace", brief::<kinds::cyber_trace::CyberTrace>),
    ("Prismatic Nova", brief::<kinds::prismatic_nova::PrismaticNova>),
    ("Arcane Sigil", brief::<kinds::arcane_sigil::ArcaneSigil>),
    ("Inferno Flame", brief::<kinds::inferno_flame::InfernoFlame>),
    ("Phantom Merge", brief::<kinds::phantom_merge::PhantomMerge>),
    ("Rubber Slime", brief::<kinds::slime::Slime>),
    ("Quantum Tunnel", brief::<kinds::quantum_tunnel::QuantumTunnel>),
    ("Kawaii Shower", brief::<kinds::kawaii_shower::KawaiiShower>),
    (ELENYAN, |start| match start.cat {
        STAR_CAT => Box::new(kinds::star_cat::StarCat::new(&start.scene, start.at)),
        cat => Box::new(kinds::elenyan::Elenyan::new(&start.scene, start.at, cat)),
    }),
];

/// 種類を選べる演出。
pub const ELENYAN: &str = "Elenyan";
/// エレニャンの種類の数。1 から、子猫、黒猫、白猫、星空の猫。
pub const CATS: usize = STAR_CAT;
const STAR_CAT: usize = 4;

/// 演出を出さないことを表す名前。
pub const OFF: &str = "off";

/// 選べる名前。`OFF` から始まる。
pub fn names() -> impl Iterator<Item = &'static str> {
    std::iter::once(OFF).chain(EFFECTS.iter().map(|(name, _)| *name))
}
