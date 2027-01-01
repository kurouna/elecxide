//! エレニャン。カーソルを追いかけて歩く猫。子猫、黒猫、白猫がいる。追い付けば止まり、長く待つと眠る。

mod art;

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use constants::effects::{CAT_WIDTH, DOZE_AFTER, TICK};

use crate::shape::{Area, Point, Shape};
use crate::stage::Next;
use crate::tools::dice::Dice;
use crate::{Effect, Scene};
use art::{Art, Part, SIZE};

/// カーソルから、待つ所までの差。文字に重ならないように下へずらす。
const OFFSET: Point = Point::new(0., 30.);
/// 1 コマで残りの何割を詰めるかと、その上限。
const APPROACH: f32 = 0.1;
const MAX_STEP: f32 = 3.;
/// 止まっていて時間が空いても、1 度に進めるのはここまで。
const MAX_TICKS: u32 = 3;
/// これより離れていれば歩く。
const ARRIVED: f32 = 6.;
/// 画面の縁から、体が隠れるまでの幅。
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

/// 1 コマで進む距離。
pub fn step_length(distance: f32) -> f32 {
    if distance <= 0.01 { 0. } else { (distance * APPROACH).min(MAX_STEP) }
}

/// 画面の外に取り残されたとき、歩いて入り始める所。来る向きは変えない。
///
/// 行き先も画面の外にあれば、連れてこない。
pub fn entry_point(at: Point, target: Point, pane: &Area) -> Option<Point> {
    if !pane.contains(target, 0.) || pane.contains(at, ENTRY_MARGIN) {
        return None;
    }
    let away = at - target;
    // 行き先から猫へ引いた線の上で、画面に余白を足した範囲に収まるいちばん遠い所
    let reach = |away: f32, from: f32, low: f32, size: f32| match away {
        a if a > 0. => (low + size + ENTRY_MARGIN - from) / a,
        a if a < 0. => (low - ENTRY_MARGIN - from) / a,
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
    target: Point,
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
    pub fn new(caret: Point, cat: usize) -> Self {
        let at = caret + OFFSET;
        Self {
            art: art::of(cat),
            at,
            target: at,
            faces_left: false,
            is_walking: false,
            steps: 0,
            rested: 0,
            mood: Mood::Awake,
        }
    }

    fn doze_ticks() -> u32 {
        (DOZE_AFTER.as_nanos() / TICK.as_nanos()) as u32
    }

    fn walk(&mut self, scene: &Scene, ticks: u32) {
        let ticks = ticks.min(MAX_TICKS);
        self.at = entry_point(self.at, self.target, &scene.pane).unwrap_or(self.at);
        let left = self.target - self.at;
        for _ in 0..ticks {
            let left = self.target - self.at;
            self.at = self.at + left * (step_length(left.length()) / left.length().max(f32::EPSILON));
        }
        self.is_walking = left.length() > ARRIVED;
        if self.is_walking {
            self.steps = self.steps.wrapping_add(ticks);
        } else {
            // 止まってから、わずかに滑って見えないように
            self.at = self.target;
        }
        if left.x.abs() > 1.2 {
            self.faces_left = left.x < 0.;
        } else if self.at.x > scene.pane.x + scene.pane.width - EDGE {
            self.faces_left = true;
        } else if self.at.x < scene.pane.x + EDGE {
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
        self.target = to + OFFSET;
        self.rested = 0;
        if self.mood == Mood::Dozing {
            self.mood = Mood::Drowsy(DROWSY_TICKS);
        }
    }

    fn scrolled(&mut self, by: Point) {
        (self.at, self.target) = (self.at + by, self.target + by);
    }

    fn tick(&mut self, scene: &Scene, ticks: u32) -> Next {
        match self.mood {
            Mood::Dozing => return Next::Stop,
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
        match Self::doze_ticks().checked_sub(self.rested) {
            Some(left) if left > 0 => Next::After(duration(left)),
            _ => {
                self.mood = Mood::Dozing;
                Next::Stop
            }
        }
    }

    fn shapes(&self, _: &Scene, out: &mut Vec<Shape>) {
        let scale = CAT_WIDTH / SIZE.x;
        // 足もとに近い点を、猫の位置にする
        let anchor = Point::new(SIZE.x * 0.5, SIZE.y * 0.7);
        let side = if self.faces_left { -1. } else { 1. };
        let place = |q: Point| {
            let q = (q - anchor) * scale;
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
        let above = Point::new(across, -SIZE.y * 0.7 * scale - BUBBLE / 2.);
        out.push(Shape::Text { at: self.at + above, size: BUBBLE, text: bubble });
    }
}
