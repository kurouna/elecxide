//! 猫の歩き方。項目は elecxzy の `elenyanMotion.test.ts` と同じ。

use std::time::Duration;

use constants::effects::DOZE_AFTER;
use effects::kinds::elenyan::{ENTRY_MARGIN, entry_point, step_length};
use effects::{Area, Next, Point, Seen, Shape};
use proptest::prelude::*;

use crate::{HOME, center, run, seen, stage, ticks};

const PANE: Area = Area { x: 0., y: 1000., width: 800., height: 600. };

#[test]
fn a_step_is_a_tenth_of_the_way_up_to_3px() {
    assert!((step_length(20.) - 2.).abs() < 0.001);
    assert_eq!(step_length(500.), 3.);
}

#[test]
fn it_stands_still_once_it_has_arrived() {
    assert_eq!(step_length(0.), 0.);
    assert_eq!(step_length(0.01), 0.);
}

#[test]
fn a_cat_on_screen_is_left_alone() {
    let caret = Point::new(400., 1300.);
    assert_eq!(entry_point(Point::new(10., 1010.), caret, &PANE), None);
    assert_eq!(entry_point(Point::new(400., 1000. - ENTRY_MARGIN + 1.), caret, &PANE), None);
}

#[test]
fn a_cat_left_behind_comes_in_from_its_own_side() {
    let caret = Point::new(400., 1300.);
    let above = entry_point(Point::new(400., 0.), caret, &PANE).expect("上から");
    assert!((above - Point::new(400., 1000. - ENTRY_MARGIN)).length() < 0.01);
    let below = entry_point(Point::new(400., 9000.), caret, &PANE).expect("下から");
    assert!((below - Point::new(400., 1600. + ENTRY_MARGIN)).length() < 0.01);
}

#[test]
fn it_does_not_come_while_the_caret_is_off_screen() {
    assert_eq!(entry_point(Point::new(400., 0.), Point::new(400., 5000.), &PANE), None);
}

#[test]
fn it_walks_below_the_caret_and_stops() {
    let mut stage = stage("Elenyan");
    let start = center(&stage.shapes());
    let by = Point::new(200., 40.);
    stage.show(Some(seen(HOME + by)), Duration::ZERO);
    let now = run(&mut stage, Duration::ZERO, 30);
    let halfway = center(&stage.shapes());
    assert!(halfway.x > start.x + 50. && halfway.x < start.x + 150.);
    let now = run(&mut stage, now, 200);
    assert!((center(&stage.shapes()) - start - by).length() < 0.5);
    assert_ne!(stage.next(now), Next::Frame, "着いたら休む");
}

#[test]
fn it_faces_the_way_it_walks() {
    let mut stage = stage("Elenyan");
    // 頭は体より前にある。点は頭のほうに多い
    let lean = |shapes: &[Shape]| {
        let xs: Vec<_> = crate::points(shapes).iter().map(|p| p.x).collect();
        let (low, high) = xs.iter().fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
        xs.iter().sum::<f32>() / xs.len() as f32 - (low + high) / 2.
    };
    stage.show(Some(seen(Point::new(500., 100.))), Duration::ZERO);
    let now = run(&mut stage, Duration::ZERO, 10);
    assert!(lean(&stage.shapes()) > 0.);
    stage.show(Some(seen(Point::new(20., 100.))), now);
    run(&mut stage, now, 10);
    assert!(lean(&stage.shapes()) < 0.);
}

fn says(stage: &effects::Stage<u32>, what: &str) -> bool {
    stage.shapes().iter().any(|s| matches!(s, Shape::Text { text, .. } if *text == what))
}

fn bubble_x(stage: &effects::Stage<u32>) -> f32 {
    let text = |s: &Shape| if let Shape::Text { at, .. } = s { Some(at.x) } else { None };
    stage.shapes().iter().find_map(text).expect("吹き出し")
}

#[test]
fn the_bubble_is_over_the_head() {
    let mut stage = stage("Elenyan");
    let asleep = DOZE_AFTER * 2;
    stage.advance(asleep);
    stage.show(Some(seen(Point::new(5., 100.))), asleep);
    run(&mut stage, asleep, 125);
    assert!(says(&stage, "❗"));
    assert!(bubble_x(&stage) + 9. < center(&stage.shapes()).x);
}

#[test]
fn it_dozes_off_and_is_startled_awake() {
    let mut stage = stage("Elenyan");
    let now = run(&mut stage, Duration::ZERO, 2);
    assert!(!says(&stage, "💤"));
    let asleep = now + DOZE_AFTER + Duration::from_secs(1);
    stage.advance(asleep);
    assert!(says(&stage, "💤"));
    // 点滅も済んでいるので、もう何もしない
    assert_eq!(stage.next(asleep), Next::Stop);

    let to = HOME + Point::new(100., 0.);
    stage.show(Some(seen(to)), asleep);
    let now = run(&mut stage, asleep, 60);
    assert!(says(&stage, "💤"), "すぐには気付かない");
    let now = run(&mut stage, now, 70);
    assert!(says(&stage, "❗"));
    assert!(bubble_x(&stage) + 9. > center(&stage.shapes()).x, "右を向いて歩くなら、右上");
    run(&mut stage, now, 120);
    assert!(!says(&stage, "❗") && !says(&stage, "💤"));
}

#[test]
fn a_cat_far_away_walks_in_after_a_jump() {
    let mut stage = stage("Elenyan");
    let away = Point::new(0., -50_000.);
    let now = ticks(1);
    stage.show(Some(Seen { shift: away, ..seen(HOME) }), now);
    run(&mut stage, now, 2);
    assert!(center(&stage.shapes()).y > -2. * ENTRY_MARGIN);
}

proptest! {
    #[test]
    fn it_never_overshoots(distance in 0f32..5000.) {
        let step = step_length(distance);
        prop_assert!(step >= 0. && step <= distance);
    }

    /// 猫と行き先を結ぶ線の上で、画面のすぐ外。
    #[test]
    fn it_enters_on_the_line_to_the_caret(
        (x, y) in (-5000f32..5000., -5000f32..9000.),
        (tx, ty) in (0f32..800., 1000f32..1600.),
    ) {
        let (at, target) = (Point::new(x, y), Point::new(tx, ty));
        let Some(entry) = entry_point(at, target, &PANE) else { return Ok(()) };
        let (whole, part) = (at - target, entry - target);
        let cross = (whole.x * part.y - whole.y * part.x) / whole.length();
        prop_assert!(cross.abs() < 0.1);
        prop_assert!(part.length() <= whole.length() + 0.1);
        let edges = [entry.x + ENTRY_MARGIN, entry.x - 800. - ENTRY_MARGIN,
            entry.y - 1000. + ENTRY_MARGIN, entry.y - 1600. - ENTRY_MARGIN];
        prop_assert!(edges.iter().any(|d| d.abs() < 0.1));
    }
}
