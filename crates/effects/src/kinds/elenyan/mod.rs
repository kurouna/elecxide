//! エレニャン。カーソルを追いかけて歩く猫。子猫、黒猫、白猫がいる。追い付けば止まり、長く待つと眠る。

mod art;

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use constants::effects::{CAT_WIDTH, TICK};

use crate::shape::{Area, Point, Shape};
use crate::stage::Next;
use crate::tools::dice::Dice;
use crate::tools::motion::DOZE_TICKS;
use crate::{Effect, Scene};
use art::{Art, Part, SIZE};

// 長さは、行の高さが標準のときのもの。文字の大きさに合わせて伸び縮みする (`Scene::unit`)

/// 絵の、足もとに近い点。ここを猫の位置にする。
const ANCHOR: Point = Point::new(SIZE.x * 0.5, SIZE.y * 0.7);
const SCALE: f32 = CAT_WIDTH / SIZE.x;
/// 猫の位置から、頭の上までと、足の裏まで。
const ABOVE: f32 = ANCHOR.y * SCALE;
const BELOW: f32 = (SIZE.y - ANCHOR.y) * SCALE;
/// カーソルから、待つ所までの下への差。文字に重ならないようにする。
const DROP: f32 = 30.;
/// カーソルの行の上に立つときの、行の真ん中からの隙間。
const GAP: f32 = 12.;
/// 1 コマで残りの何割を詰めるかと、その上限。
const APPROACH: f32 = 0.1;
const MAX_STEP: f32 = 3.;
/// 止まっていて時間が空いても、1 度に進めるのはここまで。
const MAX_TICKS: u32 = 3;
/// これより離れていれば歩く。
const ARRIVED: f32 = 6.;
/// 画面の縁から、体が隠れるまでの幅。標準の大きさの猫のもの。
pub const ENTRY_MARGIN: f32 = 40.;
/// 縁の近くで待つときは、内側を向く。
const EDGE: f32 = 30.;
/// 眠っているときに動かしてから、気付くまでと、驚いている間。
const DROWSY_TICKS: u32 = 120;
const STARTLED_TICKS: u32 = 37;
/// 吹き出しの大きさ。
const BUBBLE: f32 = 18.;
/// 歩く 1 周期。
const GAIT_TICKS: f32 = 22.;

/// カーソルに付いて待つ所。下の行に重ね、ペインの下の端で足りなければ、カーソルの行の上に立つ。
///
/// どちらも入らないミニバッファのような所では、下から顔をのぞかせる。
fn place_to_wait(scene: &Scene, caret: Point) -> Point {
    let (pane, u) = (scene.pane, scene.unit());
    let (below, above) = (caret.y + DROP * u, caret.y - (GAP + BELOW) * u);
    let (top, bottom) = (pane.y, pane.y + pane.height);
    let y = if below + BELOW * u <= bottom || !pane.contains(caret, 0.) {
        below
    } else if above - ABOVE * u >= top {
        above
    } else {
        top + (ABOVE + 2.) * u
    };
    Point::new(caret.x, y)
}

/// 1 コマで進む距離。
pub fn step_length(distance: f32) -> f32 {
    if distance <= 0.01 { 0. } else { (distance * APPROACH).min(MAX_STEP) }
}

/// 画面の外に取り残されたとき、歩いて入り始める所。来る向きは変えない。
///
/// 行き先も画面の外にあれば、連れてこない。
pub fn entry_point(at: Point, target: Point, pane: &Area, margin: f32) -> Option<Point> {
    if !pane.contains(target, 0.) || pane.contains(at, margin) {
        return None;
    }
    let away = at - target;
    // 行き先から猫へ引いた線の上で、画面に余白を足した範囲に収まるいちばん遠い所
    let reach = |away: f32, from: f32, low: f32, size: f32| match away {
        a if a > 0. => (low + size + margin - from) / a,
        a if a < 0. => (low - margin - from) / a,
        _ => 1.,
    };
    let across = reach(away.x, target.x, pane.x, pane.width);
    let down = reach(away.y, target.y, pane.y, pane.height);
    Some(target + away * across.min(down).min(1.))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mood {
    Awake,
    /// 眠っている。カーソルが動くまで起きない。
    Dozing,
    /// 動いたことに、まだ気付いていない。残り。
    Drowsy(u32),
    /// 気付いて驚いている。残り。
    Startled(u32),
}

#[derive(Debug)]
pub(crate) struct Elenyan {
    art: &'static Art,
    at: Point,
    caret: Point,
    /// 行き先。
    target: Point,
    /// 1 の長さ。
    unit: f32,
    faces_left: bool,
    is_walking: bool,
    /// 歩き始めてからのコマ。
    steps: u32,
    /// 止まってからのコマ。
    rested: u32,
    mood: Mood,
}

fn duration(ticks: u32) -> Duration {
    TICK * ticks
}

impl Elenyan {
    pub fn new(scene: &Scene, caret: Point, cat: usize) -> Self {
        let at = place_to_wait(scene, caret);
        Self {
            art: art::of(cat),
            at,
            caret,
            target: at,
            unit: scene.unit(),
            faces_left: false,
            is_walking: false,
            steps: 0,
            rested: 0,
            mood: Mood::Awake,
        }
    }

    fn walk(&mut self, scene: &Scene, ticks: u32) {
        let ticks = ticks.min(MAX_TICKS);
        let u = scene.unit();
        (self.unit, self.target) = (u, place_to_wait(scene, self.caret));
        self.at = entry_point(self.at, self.target, &scene.pane, ENTRY_MARGIN * u).unwrap_or(self.at);
        let left = self.target - self.at;
        for _ in 0..ticks {
            let left = self.target - self.at;
            self.at = self.at + left * (step_length(left.length() / u) * u / left.length().max(f32::EPSILON));
        }
        self.is_walking = left.length() > ARRIVED * u;
        if self.is_walking {
            self.steps = self.steps.wrapping_add(ticks);
        } else {
            // 止まってから、わずかに滑って見えないように
            self.at = self.target;
        }
        if left.x.abs() > 1.2 * u {
            self.faces_left = left.x < 0.;
        } else if self.at.x > scene.pane.x + scene.pane.width - EDGE * u {
            self.faces_left = true;
        } else if self.at.x < scene.pane.x + EDGE * u {
            self.faces_left = false;
        }
    }

    /// 絵の中の点を、今の姿勢に動かす。
    fn posed(&self, part: Part, q: Point) -> Point {
        let &Art { hip, tail_root, eyes, .. } = self.art;
        let phase = self.steps as f32 / GAIT_TICKS;
        let turn = |q: Point, root: Point, angle: f32| root + (q - root).turned(angle);
        let sleeps = matches!(self.mood, Mood::Dozing | Mood::Drowsy(_));
        let sunk = if sleeps { Point::new(0., 5.) } else { Point::default() };
        match part {
            Part::Leg(_) if sleeps => Point::new(q.x, hip + (q.y - hip) * 0.32) + sunk,
            Part::Leg(first) if self.is_walking => {
                let swing = (phase * TAU).cos() * 25f32.to_radians();
                // 付け根は体に隠れるので、真上の点で回してよい
                turn(q, Point::new(q.x, hip), if first { swing } else { -swing })
            }
            Part::Leg(_) => q,
            Part::Tail if sleeps => turn(q, tail_root, -18f32.to_radians()) + sunk,
            Part::Tail if self.is_walking => {
                turn(q, tail_root, (phase * TAU / 1.25).sin() * 17f32.to_radians())
            }
            Part::Tail => q,
            Part::Eyes if sleeps => Point::new(q.x, eyes + (q.y - eyes) * 0.12) + sunk,
            Part::Eyes | Part::Body => {
                let jump = match self.mood {
                    Mood::Startled(left) => 5. * (left as f32 / STARTLED_TICKS as f32 * PI).sin(),
                    _ if self.is_walking => 2. * (phase * PI).sin().powi(2),
                    _ => 0.,
                };
                q + sunk - Point::new(0., jump)
            }
        }
    }
}

impl Effect for Elenyan {
    fn moved(&mut self, _: &Scene, _: Point, to: Point, _: &mut Dice) {
        self.caret = to;
        self.rested = 0;
        if self.mood == Mood::Dozing {
            self.mood = Mood::Drowsy(DROWSY_TICKS);
        }
    }

    fn scrolled(&mut self, by: Point) {
        for at in [&mut self.at, &mut self.caret, &mut self.target] {
            *at = *at + by;
        }
    }

    fn tick(&mut self, scene: &Scene, ticks: u32) -> Next {
        match self.mood {
            Mood::Dozing => {
                // ペインや字の大きさが変わっても、起こさずに、見える所へ移す
                (self.unit, self.target) = (scene.unit(), place_to_wait(scene, self.caret));
                self.at = self.target;
                return Next::Stop;
            }
            Mood::Drowsy(left) if left > ticks => {
                self.mood = Mood::Drowsy(left - ticks);
                return Next::After(duration(left - ticks));
            }
            Mood::Drowsy(_) => self.mood = Mood::Startled(STARTLED_TICKS),
            Mood::Startled(left) if left > ticks => self.mood = Mood::Startled(left - ticks),
            Mood::Startled(_) => self.mood = Mood::Awake,
            Mood::Awake => {}
        }
        self.walk(scene, ticks);
        if self.is_walking || self.mood != Mood::Awake {
            self.rested = 0;
            return Next::Frame;
        }
        self.rested = self.rested.saturating_add(ticks);
        match DOZE_TICKS.checked_sub(self.rested) {
            Some(left) if left > 0 => Next::After(duration(left)),
            _ => {
                self.mood = Mood::Dozing;
                Next::Stop
            }
        }
    }

    fn shapes(&self, _: &Scene, out: &mut Vec<Shape>) {
        let (u, scale) = (self.unit, SCALE * self.unit);
        let side = if self.faces_left { -1. } else { 1. };
        let place = |q: Point| {
            let q = (q - ANCHOR) * scale;
            self.at + Point::new(q.x * side, q.y)
        };
        for piece in &self.art.pieces {
            let points = piece.points.iter().map(|q| place(self.posed(piece.part, *q))).collect();
            out.push(match piece.width {
                Some(width) => Shape::Stroke { points, width: width * scale, color: piece.color },
                None => Shape::Fill { points, color: piece.color },
            });
        }
        let bubble = match self.mood {
            Mood::Dozing | Mood::Drowsy(_) => "💤",
            Mood::Startled(_) => "❗",
            Mood::Awake => return,
        };
        // 頭の上。左を向いていれば、左上
        let across = if self.faces_left { -CAT_WIDTH * 0.06 - BUBBLE } else { CAT_WIDTH * 0.06 };
        let above = Point::new(across, -ABOVE - BUBBLE / 2.) * u;
        out.push(Shape::Text { at: self.at + above, size: BUBBLE * u, text: bubble });
    }
}
