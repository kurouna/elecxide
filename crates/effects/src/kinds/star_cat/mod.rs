//! 星空の猫。毛皮が夜空への窓になっていて、動くと奥の星が流れる。
//!
//! 絵のコマは持たず、毎回の姿勢を計算する。足は地面を踏み、背骨はしなり、尻尾は重さを持つ。行をまたげば跳び、遠くへは
//! 星屑になって渡る。待たせると座り、さらに待つと丸まって三日月になる。

mod look;
mod pose;

use constants::effects::{DOZE_AFTER, TICK};

use crate::shape::{Point, Shape};
use crate::stage::Next;
use crate::tools::dice::Dice;
use crate::tools::motion::{between, eased};
use crate::{Effect, Scene};
use pose::{Gait, Pose, TAIL};

/// カーソルから地面まで。耳の先まで、次の行より下に収まる。
const GROUND: f32 = 57.;
/// 足もとから耳の先まで。
const HEIGHT: f32 = 48.;
/// 下に立つ所が無いときは、カーソルのある行の上に立つ。
const ABOVE: f32 = -11.;
/// カーソルの後ろに立つ距離。
const BEHIND: f32 = 22.;
/// これより縁に近いカーソルは、反対側から見る。
const EDGE: f32 = 64.;
/// これより遠くへは、星屑になって渡る。
const WARP: f32 = 420.;
const WARP_TICKS: f32 = 44.;
/// 速さの上限と、近づくほど緩めるための割合。
const FASTEST: f32 = 10.;
const APPROACH: f32 = 0.13;
/// 着いたと見なすずれと速さ。
const ARRIVED: f32 = 0.5;
const STILL: f32 = 0.12;
/// これより高さが違えば跳ぶ。
const LEVEL: f32 = 2.;
/// 走り出したと見なす速さと、走り終えたと見なす速さ。間を空けて、打つたびに振り向かないようにする。
const RUSH: f32 = 1.5;
const CALM: f32 = 0.4;
/// 座って尻尾が静まるまで。これより後は、まばたきのときだけ描き直す。
const SETTLE_TICKS: u32 = 110;
/// まばたきの間隔の範囲と、目を閉じている間。
const BLINK_EVERY: (f32, f32) = (150., 420.);
const BLINK_TICKS: u32 = 8;
/// 眠り込むのと、起き上がるのに掛ける長さ。
const CURL_TICKS: f32 = 50.;
const WAKE_TICKS: f32 = 26.;
/// 走るときにこぼす星屑の上限と、消えるまで。
const DUST_MAX: usize = 60;
const DUST_TICKS: f32 = 30.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Going {
    /// 地面の上。走るか、止まっている。
    Ground,
    /// `from` から行き先へ跳ぶ。`t` は 0 から 1。
    Leap { from: Point, t: f32 },
    /// `from` で星屑になり、行き先で元に戻る。
    Warp { from: Point, t: f32 },
}

#[derive(Clone, Copy, Debug)]
struct Dust {
    at: Point,
    speed: Point,
    age: f32,
}

#[derive(Debug)]
pub(crate) struct StarCat {
    /// 体の真下の地面。
    at: Point,
    caret: Point,
    going: Going,
    /// 右を向いていれば 1、左なら -1。向き直る間は、その間の値。
    side: f32,
    turn: f32,
    /// 右へ進む速さ。
    speed: f32,
    is_rushing: bool,
    gait: Gait,
    /// 座っている、眠っている度合い。
    sit: f32,
    curl: f32,
    /// 跳んでいる姿勢と、体の傾き。
    flight: f32,
    pitch: f32,
    /// 縦の縮みと、その速さ。着地で縮み、ばねで戻る。
    squash: f32,
    bounce: f32,
    /// 尻尾の節と、1 コマ前の位置。画面の座標。
    tail: [(Point, Point); TAIL],
    dust: Vec<Dust>,
    /// 奥の星空のずれ。本文が動けば一緒に、猫が動けば少しだけ動く。
    sky: Point,
    /// 止まってからのコマと、次のまばたきまで。
    rested: u32,
    blink: u32,
    dice: Dice,
    scene: Scene,
    unit: f32,
}

impl StarCat {
    pub fn new(scene: &Scene, caret: Point) -> Self {
        let mut cat = Self {
            at: caret,
            caret,
            going: Going::Ground,
            side: 1.,
            turn: 1.,
            speed: 0.,
            is_rushing: false,
            gait: Gait::default(),
            sit: 1.,
            curl: 0.,
            flight: 0.,
            pitch: 0.,
            squash: 0.,
            bounce: 0.,
            tail: [(Point::default(), Point::default()); TAIL],
            dust: Vec::new(),
            sky: Point::default(),
            rested: SETTLE_TICKS,
            blink: BLINK_EVERY.1 as u32,
            dice: Dice::default(),
            scene: *scene,
            unit: scene.unit(),
        };
        cat.face();
        cat.turn = cat.side;
        cat.at = cat.target();
        cat.tail = cat.pose().tail.map(|p| (cat.place(p), cat.place(p)));
        cat
    }

    fn doze_ticks() -> u32 {
        (DOZE_AFTER.as_nanos() / TICK.as_nanos()) as u32
    }

    fn sleeps(&self) -> bool {
        self.rested >= Self::doze_ticks()
    }

    /// 立つ高さ。次の行の下、無ければカーソルの行の上。
    fn ground(&self) -> f32 {
        let (pane, u) = (self.scene.pane, self.unit);
        let (below, above) = (self.caret.y + GROUND * u, self.caret.y + ABOVE * u);
        if below <= pane.y + pane.height {
            below
        } else if self.is_cramped() {
            // ミニバッファのような低い所では、下から顔だけをのぞかせる
            pane.y + (HEIGHT + 2.) * u
        } else {
            above
        }
    }

    /// 下にも上にも、体の入る所が無い。
    fn is_cramped(&self) -> bool {
        let (pane, u) = (self.scene.pane, self.unit);
        self.caret.y + GROUND * u > pane.y + pane.height && self.caret.y + (ABOVE - HEIGHT) * u < pane.y
    }

    /// 立つ所。カーソルの手前で、カーソルのほうを向く。
    fn target(&self) -> Point {
        Point::new(self.caret.x - BEHIND * self.side * self.unit, self.ground())
    }

    fn pose(&self) -> Pose {
        let mut pose = pose::on_foot(self.gait).toward(&pose::sitting(), ease_both(self.sit));
        if self.flight > 0. {
            let t = if let Going::Leap { t, .. } = self.going { t } else { 1. };
            pose = pose.toward(&pose::in_air(t), self.flight);
        }
        pose.toward(&pose::curled(), ease_both(self.curl))
    }

    /// 体の座標を、画面に移す。
    fn place(&self, p: Point) -> Point {
        const MIDDLE: Point = Point::new(0., -16.);
        let p = (p - MIDDLE).turned(self.pitch) + MIDDLE;
        let p = Point::new(p.x * (1. + 0.5 * self.squash), p.y * (1. - self.squash));
        // 向き直る途中も、紙のように薄くはしない
        let wide = self.turn.signum() * self.turn.abs().max(0.3);
        self.at + Point::new(p.x * wide, p.y) * self.unit
    }

    /// 行き先の側へ向き直る。
    fn face(&mut self) {
        let (pane, u) = (self.scene.pane, self.unit);
        if self.caret.x > pane.x + pane.width - EDGE * u {
            self.side = 1.;
        } else if self.caret.x < pane.x + EDGE * u || self.is_cramped() {
            // 低い所では、打った文字に重ならないように、カーソルの先に立つ
            self.side = -1.;
        } else {
            let ahead = (self.caret.x - self.at.x) / u;
            // 振り向くのは、カーソルが体を越えてから。1 文字ずつ行き来しても、くるくる回らない
            if ahead * self.side < -8. {
                self.side = ahead.signum();
            }
        }
    }

    /// 立つ所から離れている。
    fn is_away(&self) -> bool {
        let way = self.target() - self.at;
        way.x.abs() >= ARRIVED * self.unit || way.y.abs() > LEVEL * self.unit
    }

    fn set_out(&mut self) {
        let way = self.target() - self.at;
        let u = self.unit;
        if way.length() > WARP * u {
            self.going = Going::Warp { from: self.at, t: 0. };
            self.speed = 0.;
        } else if way.y.abs() > LEVEL * u {
            self.going = Going::Leap { from: self.at, t: 0. };
            self.speed = 0.;
        }
    }

    fn step(&mut self) {
        let u = self.unit;
        let before = self.at;
        // 起き上がってから動く
        let sleeps = self.sleeps();
        let wake = if sleeps { 1. / CURL_TICKS } else { -1. / WAKE_TICKS };
        self.curl = (self.curl + wake).clamp(0., 1.);
        let carried = if !sleeps && self.curl < 0.35 { self.go() } else { Point::default() };
        // 向き、ばね
        // 走る間は、立つ側によらず進むほうを向く
        self.is_rushing = self.speed.abs() > if self.is_rushing { CALM } else { RUSH } * u;
        let heading = if self.is_rushing { self.speed.signum() } else { self.side };
        self.turn += (heading - self.turn) * 0.28;
        self.bounce = (self.bounce - self.squash * 0.2) * 0.8;
        self.squash += self.bounce;
        let moved = self.at - before - carried;
        // 奥の空は、体ほどには動かない
        self.sky = self.sky + moved * 0.45;
        self.swing_tail(moved);
        self.shed(moved);
        if self.blink == 0 {
            self.blink = self.dice.between(BLINK_EVERY.0, BLINK_EVERY.1) as u32;
        }
        self.blink -= 1;
        let is_still = self.going == Going::Ground && moved.length() < 0.01 * u && self.speed == 0.;
        if sleeps {
            return;
        }
        self.sit = (self.sit + if is_still && self.rested > 8 { 0.06 } else { -0.14 }).clamp(0., 1.);
        self.rested = if is_still { self.rested + 1 } else { 0 };
    }

    /// 行き先へ 1 コマ分動く。返すのは、渡って一息に移った分。
    fn go(&mut self) -> Point {
        match self.going {
            Going::Ground => self.run(),
            Going::Leap { from, t } => self.leap(from, t),
            Going::Warp { from, t } => {
                let next = t + 1. / WARP_TICKS;
                self.going = Going::Warp { from, t: next };
                if next >= 0.5 {
                    // 姿の消えている間に移る
                    let by = self.target() - self.at;
                    self.carry(by);
                    self.sky = self.sky + by;
                    if next >= 1. {
                        self.land(0.05);
                    }
                    return by;
                }
            }
        }
        Point::default()
    }

    fn run(&mut self) {
        let u = self.unit;
        self.face();
        self.set_out();
        if self.going != Going::Ground {
            return;
        }
        let left = self.target().x - self.at.x;
        let wanted = (left * APPROACH).clamp(-FASTEST * u, FASTEST * u);
        self.speed += (wanted - self.speed) * 0.3;
        if left.abs() < ARRIVED * u && self.speed.abs() < STILL * u {
            self.speed = 0.;
        }
        self.at.x += self.speed;
        self.gait.speed = self.speed.abs() / u;
        self.gait.step();
        self.flight = (self.flight - 0.2).max(0.);
        self.pitch *= 0.7;
    }

    fn leap(&mut self, from: Point, t: f32) {
        let u = self.unit;
        let to = self.target();
        let far = (to - from).length() / u;
        let t = t + 1. / (15. + far * 0.045);
        self.going = Going::Leap { from, t };
        // 踏み切る前に、いちど沈む
        let rise = between(t, 0.16, 1.);
        self.flight = between(t, 0.1, 0.24);
        self.squash += (between(t, 0., 0.1) - between(t, 0.1, 0.2)) * 0.05;
        let high = (16. + far * 0.16).min(64.) * u;
        let next = from + (to - from) * rise - Point::new(0., high * 4. * rise * (1. - rise));
        let way = next - self.at;
        self.at = next;
        let pitch = way.y.atan2(way.x.abs() + 5. * u) * 0.75;
        self.pitch += (pitch.clamp(-0.9, 0.9) - self.pitch) * 0.35;
        if t >= 1. {
            self.land(0.05 + 0.05 * high / (64. * u));
        }
    }

    fn land(&mut self, force: f32) {
        self.going = Going::Ground;
        self.bounce += force;
    }

    /// 体と尻尾を、形を変えずに移す。
    fn carry(&mut self, by: Point) {
        self.at = self.at + by;
        for (at, before) in &mut self.tail {
            (*at, *before) = (*at + by, *before + by);
        }
    }

    /// 尻尾は、付け根に引かれて揺れ、ゆっくり元の形に戻る。
    fn swing_tail(&mut self, moved: Point) {
        let u = self.unit;
        let rest = self.pose().tail;
        let wave = self.gait.phase * std::f32::consts::TAU;
        let size = (self.gait.speed * 0.9).min(3.);
        let mut ahead = Point::default();
        for n in 0..TAIL {
            let far = n as f32 / (TAIL - 1) as f32;
            let sway = Point::new(0., (wave - far * 4.).sin() * size * far);
            let to = self.place(rest[n] + sway);
            let (at, before) = self.tail[n];
            let next = if n == 0 {
                to
            } else {
                // 先へ行くほど、体の動きに遅れる
                let free = at + (at - before) * 0.72 + moved * (1. - far) * 0.5;
                let next = free + (to - free) * (0.34 - 0.2 * far);
                let long = (rest[n] - rest[n - 1]).length() * u;
                let way = next - ahead;
                ahead
                    + way * ((long * 1.12).min(way.length().max(long * 0.7)) / way.length().max(f32::EPSILON))
            };
            self.tail[n] = (next, at);
            ahead = next;
        }
    }

    /// 走ると、尻尾の先から星屑がこぼれる。
    fn shed(&mut self, moved: Point) {
        for dust in &mut self.dust {
            dust.age += 1.;
            dust.at = dust.at + dust.speed;
            dust.speed = dust.speed * 0.94 + Point::new(0., 0.02 * self.unit);
        }
        self.dust.retain(|dust| dust.age < DUST_TICKS);
        let far = moved.length() / self.unit;
        if self.dust.len() < DUST_MAX && self.dice.between(0., 1.) < (far - 0.8) * 0.3 {
            let speed =
                Point::toward(self.dice.angle(), self.dice.between(0.1, 0.7) * self.unit) + moved * 0.12;
            self.dust.push(Dust { at: self.tail[TAIL - 1].0, speed, age: 0. });
        }
    }
}

/// 出も入りもゆっくり。
fn ease_both(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

impl Effect for StarCat {
    fn moved(&mut self, scene: &Scene, _: Point, to: Point, _: &mut Dice) {
        self.caret = to;
        self.rested = 0;
        (self.scene, self.unit) = (*scene, scene.unit());
    }

    fn scrolled(&mut self, by: Point) {
        self.carry(by);
        for p in [&mut self.caret, &mut self.sky] {
            *p = *p + by;
        }
        if let Going::Leap { from, .. } | Going::Warp { from, .. } = &mut self.going {
            *from = *from + by;
        }
        self.dust.iter_mut().for_each(|dust| dust.at = dust.at + by);
    }

    fn tick(&mut self, scene: &Scene, ticks: u32) -> Next {
        (self.scene, self.unit) = (*scene, scene.unit());
        if self.rested > 0 && scene.pane.contains(self.caret, 0.) {
            // ペインが狭まるか、本文が送られて切れるなら、立つ所を選び直す。カーソルが見えない間は、戻るのを待つ
            self.face();
            if self.is_away() {
                self.rested = 0;
            }
        }
        let mut left = ticks;
        while left > 0 {
            let idle = self.idle_ticks();
            if idle == 0 {
                self.step();
                left -= 1;
            } else {
                // 止まっている間は、時計だけ進める
                let passed = idle.min(left);
                self.rested = self.rested.saturating_add(passed);
                self.blink = self.blink.saturating_sub(passed);
                if self.blink == 0 {
                    self.blink = self.dice.between(BLINK_EVERY.0, BLINK_EVERY.1) as u32;
                }
                left -= passed;
            }
        }
        match self.idle_ticks() {
            0 => Next::Frame,
            _ if self.curl >= 1. => Next::Stop,
            idle => Next::After(TICK * idle),
        }
    }

    fn shapes(&self, scene: &Scene, out: &mut Vec<Shape>) {
        look::draw(self, scene, out);
    }
}

impl StarCat {
    /// 次に姿が変わるまでのコマ。動いている間は 0。
    fn idle_ticks(&self) -> u32 {
        if self.sleeps() {
            return if self.curl >= 1. && self.dust.is_empty() { u32::MAX } else { 0 };
        }
        if self.rested < SETTLE_TICKS || self.curl > 0. {
            return 0;
        }
        // 目を閉じる時、開ける時、眠り込む時の、早いほう
        let blink = if self.blink > BLINK_TICKS { self.blink - BLINK_TICKS } else { self.blink.max(1) };
        blink.min(Self::doze_ticks() - self.rested)
    }

    fn is_blinking(&self) -> bool {
        self.blink <= BLINK_TICKS
    }

    /// 体の濃さ。星屑になって渡る間は消える。
    fn presence(&self) -> f32 {
        match self.going {
            Going::Warp { t, .. } => (1. - between(t, 0., 0.25)).max(between(t, 0.72, 1.)),
            _ => 1.,
        }
    }

    /// 渡る星屑 1 粒の所。`seed` は粒ごとに違う 0 から 1 の数 2 つ、`spot` は体の中の位置。
    fn stream(&self, from: Point, t: f32, seed: (f32, f32), spot: Point) -> Point {
        let to = self.target();
        let t = eased(between(t, seed.0 * 0.3, 0.62 + seed.0 * 0.3)).powf(1.6);
        let way = to - from;
        let across = Point::new(-way.y, way.x) * (1. / way.length().max(f32::EPSILON));
        let bow = (seed.1 - 0.5) * 90. * self.unit * (std::f32::consts::PI * t).sin();
        from + way * t + across * bow + spot * self.unit
    }
}
