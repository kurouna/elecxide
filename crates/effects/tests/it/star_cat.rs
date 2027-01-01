//! 星空の猫。歩き、跳び、渡り、座り、眠る。

use std::time::Duration;

use constants::effects::DOZE_AFTER;
use effects::{CATS, Next, Point, Seen, Shape, Stage};
use proptest::prelude::*;
use style::Color;

use crate::{HOME, center, points, run, seen, stage_with, ticks};

const MIDDLE: Point = Point::new(400., 300.);

/// `at` にカーソルを置いて始める。
fn cat_at(at: Point) -> (Stage<u32>, Duration) {
    let mut stage = stage_with("Elenyan", CATS);
    stage.choose(effects::Choice { name: "Elenyan", cat: CATS, is_smooth: false });
    stage.show(Some(Seen { key: 2, ..seen(at) }), Duration::ZERO);
    (stage, Duration::ZERO)
}

fn go(stage: &mut Stage<u32>, to: Point, now: Duration) {
    stage.show(Some(Seen { key: 2, ..seen(to) }), now);
}

/// 毛皮の点。
fn fur(stage: &Stage<u32>) -> Vec<Point> {
    let fur = stage.shapes().into_iter().filter_map(|s| match s {
        Shape::Shade { points, .. } => Some(points),
        _ => None,
    });
    fur.flatten().collect()
}

fn lowest(stage: &Stage<u32>) -> f32 {
    fur(stage).iter().fold(f32::MIN, |low, p| low.max(p.y))
}

fn highest(stage: &Stage<u32>) -> f32 {
    fur(stage).iter().fold(f32::MAX, |high, p| high.min(p.y))
}

#[test]
fn it_waits_below_the_line_of_the_caret() {
    let (mut stage, now) = cat_at(MIDDLE);
    run(&mut stage, now, 200);
    assert!(highest(&stage) > MIDDLE.y + 10., "カーソルの行に重ならない");
    assert!((center(&stage.shapes()).x - MIDDLE.x).abs() < 40.);
}

#[test]
fn it_stands_on_the_line_when_there_is_no_room_below() {
    let bottom = Point::new(400., 590.);
    let (mut stage, now) = cat_at(MIDDLE);
    go(&mut stage, bottom, now);
    run(&mut stage, now, 250);
    assert!(lowest(&stage) < bottom.y - 5.);
    // そこで初めて現れたときも
    let (stage, _) = cat_at(bottom);
    assert!(lowest(&stage) < bottom.y - 5.);
}

fn in_pane(height: f32, caret: Point) -> Seen<u32> {
    let pane = effects::Area { x: 0., y: 0., width: 800., height };
    Seen { key: 2, scene: effects::Scene { pane, ..crate::scene() }, ..seen(caret) }
}

/// ミニバッファで選んでいる間も、猫が見える。打った文字には重ならない。
#[test]
fn it_peeks_into_a_low_pane() {
    for (height, y) in [(28., 14.), (60., 10.)] {
        let mut stage: Stage<u32> = Stage::default();
        stage.choose(effects::Choice { name: "Elenyan", cat: CATS, is_smooth: false });
        let caret = Point::new(200., y);
        stage.show(Some(in_pane(height, caret)), Duration::ZERO);
        let shown = fur(&stage).into_iter().filter(|p| (0. ..height).contains(&p.y));
        let shown: Vec<_> = shown.collect();
        assert!(shown.len() > 20, "{height}: {}", shown.len());
        let peeks = (0. ..height).contains(&highest(&stage));
        assert!(peeks, "{height}: 耳の先まで見える");
        assert!(shown.iter().all(|p| p.x > caret.x - 2.), "{height}: 打った文字の上");
    }
}

/// カーソルが動かなくても、ペインが狭まったら立ち直す。
#[test]
fn it_moves_when_the_pane_shrinks() {
    let (mut stage, now) = cat_at(MIDDLE);
    let now = run(&mut stage, now, 200);
    assert!(lowest(&stage) > 340.);
    let small = in_pane(330., MIDDLE);
    stage.show(Some(small), now);
    assert_eq!(stage.next(now), Next::Frame);
    for n in 1..200 {
        stage.advance(now + ticks(n));
    }
    assert!(lowest(&stage) < 330.);
}

/// 読むために本文を送って戻っても、猫は元の所で休んだまま。
#[test]
fn it_stays_while_the_text_goes_away_and_back() {
    for cat in 1..=CATS {
        for (by, count) in [(-60., 100), (-6000., 1), (6000., 1)] {
            let mut stage = stage_with("Elenyan", cat);
            let mut now = run(&mut stage, Duration::ZERO, 200);
            let before = center(&stage.shapes());
            for _ in 0..count {
                stage.show(Some(Seen { caret: None, shift: Point::new(0., by), ..seen(HOME) }), now);
            }
            now = run(&mut stage, now, 100);
            let shift = Point::new(0., -by * count as f32);
            stage.show(Some(Seen { shift, ..seen(HOME) }), now);
            run(&mut stage, now, 1);
            assert!((center(&stage.shapes()) - before).length() < 2., "{cat}: {by}");
        }
    }
}

#[test]
fn it_moves_when_the_text_carries_it_off_the_pane() {
    let (mut stage, now) = cat_at(MIDDLE);
    let now = run(&mut stage, now, 200);
    let shift = Point::new(0., 285.);
    stage.show(Some(Seen { key: 2, shift, ..seen(MIDDLE + shift) }), now);
    assert_eq!(stage.next(now), Next::Frame, "次のまばたきまで待たない");
    run(&mut stage, now, 200);
    assert!(lowest(&stage) < 600.);
}

/// 目が、体の真ん中からどちらに寄っているか。まばたきの間は `None`。
fn face(stage: &Stage<u32>) -> Option<f32> {
    let shapes = stage.shapes();
    let eyes = shapes.iter().filter_map(|s| match s {
        Shape::Fill { points, color: Color(0x8ff6_ffff) } if points.len() > 8 => Some(points.clone()),
        _ => None,
    });
    let eyes: Vec<_> = eyes.flatten().collect();
    let middle = |all: &[Point]| all.iter().map(|p| p.x).sum::<f32>() / all.len() as f32;
    (!eyes.is_empty()).then(|| middle(&eyes) - middle(&fur(stage)))
}

/// 長く走る間は、進むほうを向く。着いたら、立つ側を向く。
#[test]
fn it_does_not_run_backwards() {
    let mut stage: Stage<u32> = Stage::default();
    stage.choose(effects::Choice { name: "Elenyan", cat: CATS, is_smooth: false });
    stage.show(Some(in_pane(60., Point::new(100., 10.))), Duration::ZERO);
    assert!(face(&stage).is_some_and(|x| x < 0.), "カーソルの先で、左を向く");
    stage.show(Some(in_pane(60., Point::new(400., 10.))), Duration::ZERO);
    let now = run(&mut stage, Duration::ZERO, 25);
    assert!(face(&stage).is_some_and(|x| x > 0.), "右へ走る");
    run(&mut stage, now, 200);
    assert!(face(&stage).is_some_and(|x| x < 0.));
}

/// 低いペインで打ち続けても、1 文字ごとに振り向かない。
#[test]
fn it_does_not_turn_at_every_letter() {
    for (width, wait) in [(8.4, 5), (16.8, 10), (16.8, 15)] {
        let mut stage: Stage<u32> = Stage::default();
        stage.choose(effects::Choice { name: "Elenyan", cat: CATS, is_smooth: false });
        let mut now = Duration::ZERO;
        let (mut turns, mut last) = (0, -1.);
        for n in 0..30_u8 {
            stage.show(Some(in_pane(60., Point::new(100. + width * f32::from(n), 10.))), now);
            for _ in 0..wait {
                now = run(&mut stage, now, 1);
                let side = face(&stage).map_or(last, f32::signum);
                turns += u32::from(side != last);
                last = side;
            }
        }
        assert!(turns <= 2, "{width} と {wait}: {turns}");
    }
}

/// ほかのウィンドウに移っている間も、着くまでは動き、まばたきはしない。
#[test]
fn unwatched_it_only_finishes_its_way() {
    for cat in 1..=CATS {
        let mut stage = stage_with("Elenyan", cat);
        stage.show(Some(seen(HOME + Point::new(300., 200.))), Duration::ZERO);
        assert_eq!(stage.next_unwatched(), Next::Frame, "{cat}");
        run(&mut stage, Duration::ZERO, 600);
        assert_eq!(stage.next_unwatched(), Next::Stop, "{cat}");
    }
}

#[test]
fn it_faces_the_caret_from_inside_the_pane() {
    for x in [3., 797.] {
        let (mut stage, now) = cat_at(MIDDLE);
        go(&mut stage, Point::new(x, 300.), now);
        run(&mut stage, now, 250);
        assert!(fur(&stage).iter().all(|p| p.x > 0. && p.x < 800.), "{x}");
        let (stage, _) = cat_at(Point::new(x, 300.));
        assert!(fur(&stage).iter().all(|p| p.x > 0. && p.x < 800.), "初めから {x}");
    }
}

#[test]
fn it_runs_along_a_line_and_leaps_over_lines() {
    let height = |to: Point| {
        let (mut stage, now) = cat_at(MIDDLE);
        let ground = lowest(&stage);
        go(&mut stage, to, now);
        let low = (1..=80).map(|n| (stage.advance(ticks(n)), lowest(&stage)).1);
        ground - low.fold(f32::MAX, f32::min)
    };
    assert!(height(MIDDLE + Point::new(200., 0.)) < 8., "同じ行なら、地面を走る");
    assert!(height(MIDDLE - Point::new(0., 20.)) > 25., "上の行へは跳び上がる");
}

#[test]
fn it_crosses_a_long_way_as_stardust() {
    let (mut stage, now) = cat_at(Point::new(100., 60.));
    go(&mut stage, Point::new(700., 400.), now);
    let now = run(&mut stage, now, 22);
    assert!(fur(&stage).is_empty(), "途中では、体が見えない");
    assert!(points(&stage.shapes()).len() > 100);
    run(&mut stage, now, 40);
    assert!((center(&stage.shapes()) - Point::new(690., 430.)).length() < 40.);
}

#[test]
fn it_follows_even_when_left_far_off_screen() {
    let (mut stage, now) = cat_at(MIDDLE);
    let shift = Point::new(0., -50_000.);
    stage.show(Some(Seen { key: 2, shift, ..seen(MIDDLE) }), now);
    run(&mut stage, now, 60);
    assert!((center(&stage.shapes()) - MIDDLE).length() < 60.);
}

#[test]
fn waiting_costs_only_a_blink() {
    let (mut stage, now) = cat_at(MIDDLE);
    go(&mut stage, MIDDLE + Point::new(9., 0.), now);
    let mut now = run(&mut stage, now, 300);
    let (mut wakes, end) = (0, now + Duration::from_secs(60));
    while now < end {
        // カーソルの点滅も数えないように、止まるまで待つ
        match stage.next(now) {
            Next::Frame => panic!("座っている間に、毎コマ描き直している"),
            Next::After(wait) => now += wait.max(ticks(1)),
            Next::Stop => panic!("眠るまでは、まばたきをする"),
        }
        stage.advance(now);
        wakes += 1;
    }
    assert!(wakes < 80, "{wakes}");
}

#[test]
fn it_falls_asleep_as_a_crescent_and_wakes_up() {
    let (mut stage, now) = cat_at(MIDDLE);
    let awake = run(&mut stage, now, 200);
    let tall = lowest(&stage) - highest(&stage);
    let asleep = awake + DOZE_AFTER + Duration::from_secs(3);
    stage.advance(asleep);
    assert_eq!(stage.next(asleep), Next::Stop, "眠れば、もう何もしない");
    assert!(lowest(&stage) - highest(&stage) < tall * 0.85);
    let to = MIDDLE + Point::new(60., 0.);
    go(&mut stage, to, asleep);
    assert_eq!(stage.next(asleep), Next::Frame);
    run(&mut stage, asleep, 300);
    assert!((lowest(&stage) - highest(&stage) - tall).abs() < 1.);
    assert!((center(&stage.shapes()).x - to.x).abs() < 40.);
}

#[test]
fn the_cats_look_different() {
    let looks: Vec<_> = (1..=CATS).map(|cat| format!("{:?}", stage_with("Elenyan", cat).shapes())).collect();
    for (n, look) in looks.iter().enumerate() {
        assert!(!looks[n + 1..].contains(look), "{}", n + 1);
    }
}

#[test]
fn another_cat_takes_over_at_once() {
    let mut stage = stage_with("Elenyan", 1);
    stage.choose(effects::Choice { name: "Elenyan", cat: 3, is_smooth: false });
    stage.show(Some(seen(HOME)), Duration::ZERO);
    assert_eq!(stage.shapes(), stage_with("Elenyan", 3).shapes());
}

proptest! {
    /// どんなに狭いペインでも、いつかは落ち着く。
    #[test]
    fn it_settles_in_any_pane(
        panes in prop::collection::vec((0f32..200., 0f32..150., 0f32..1., 0f32..1., 0u32..60), 1..8),
        line_height in 8f32..60.,
    ) {
        for cat in 1..=CATS {
            let mut stage: Stage<u32> = Stage::default();
            stage.choose(effects::Choice { name: "Elenyan", cat, is_smooth: false });
            let mut now = Duration::ZERO;
            for (width, height, x, y, wait) in &panes {
                let pane = effects::Area { x: 0., y: 0., width: *width, height: *height };
                let scene = effects::Scene { pane, line_height, ..crate::scene() };
                stage.show(Some(Seen { scene, ..seen(Point::new(x * width, y * height)) }), now);
                now = run(&mut stage, now, *wait);
            }
            now = run(&mut stage, now, 500);
            prop_assert!(stage.next(now) != Next::Frame, "{cat}");
        }
    }

    /// どこへ何度動かしても、最後はカーソルのそばで休み、体はちぎれない。
    #[test]
    fn it_always_arrives_in_one_piece(moves in prop::collection::vec((20f32..780., 20f32..580., 0u32..90), 1..25)) {
        let (mut stage, mut now) = cat_at(MIDDLE);
        let mut to = MIDDLE;
        for (x, y, wait) in moves {
            to = Point::new(x, y);
            go(&mut stage, to, now);
            now = run(&mut stage, now, wait);
            let fur = fur(&stage);
            if let Some(first) = fur.first() {
                prop_assert!(fur.iter().all(|p| (*p - *first).length() < 140.));
            }
        }
        now = run(&mut stage, now, 400);
        prop_assert!(stage.next(now) != Next::Frame);
        let middle = center(&stage.shapes());
        prop_assert!((middle.x - to.x).abs() < 50. && (middle.y - to.y).abs() < 60.);
    }
}
