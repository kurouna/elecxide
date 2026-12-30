//! どの演出にも通じる決まり。

use std::time::Duration;

use constants::effects::PARTICLES_MAX;
use effects::{Next, OFF, Point, Seen, Shape, Stage};
use proptest::prelude::*;

use crate::{HOME, center, is_resting, points, run, scene, seen, stage, ticks};

/// 動くもの。
fn names() -> impl Iterator<Item = &'static str> {
    effects::names().filter(|name| *name != OFF)
}

#[test]
fn unknown_names_show_nothing() {
    let mut stage = stage("Prismatic Nova");
    stage.show(Some(seen(HOME + Point::new(50., 0.))), ticks(1));
    assert!(stage.shapes().is_empty());
}

#[test]
fn moving_starts_it_and_it_comes_to_rest() {
    for name in names() {
        let mut stage = stage(name);
        let now = run(&mut stage, Duration::ZERO, 2);
        assert!(is_resting(stage.next(now)), "{name}");
        stage.show(Some(seen(HOME + Point::new(120., 0.))), now);
        assert_eq!(stage.next(now), Next::Frame, "{name}");
        assert!(!stage.shapes().is_empty(), "{name}");
        let now = run(&mut stage, now, 300);
        assert!(is_resting(stage.next(now)), "{name}");
    }
}

#[test]
fn staying_put_starts_nothing() {
    for name in ["Light Particle", "Cyber Trace"] {
        let mut stage = stage(name);
        stage.show(Some(seen(HOME)), ticks(5));
        assert!(stage.shapes().is_empty(), "{name}");
    }
}

#[test]
fn scrolling_carries_everything_along() {
    for name in names() {
        let mut stage = stage(name);
        let to = HOME + Point::new(80., 0.);
        stage.show(Some(seen(to)), Duration::ZERO);
        let before = points(&stage.shapes());
        let by = Point::new(0., -40.);
        stage.show(Some(Seen { shift: by, ..seen(to + by) }), Duration::ZERO);
        let after = points(&stage.shapes());
        assert_eq!(before.len(), after.len(), "{name}: 新しく出してはいけない");
        for (a, b) in before.iter().zip(&after) {
            assert!((*a + by - *b).length() < 0.01, "{name}");
        }
    }
}

#[test]
fn another_buffer_starts_over() {
    for name in ["Light Particle", "Cyber Trace"] {
        let mut stage = stage(name);
        stage.show(Some(seen(HOME + Point::new(80., 0.))), Duration::ZERO);
        stage.show(Some(Seen { key: 2, ..seen(HOME) }), Duration::ZERO);
        assert!(stage.shapes().is_empty(), "{name}");
    }
}

#[test]
fn turning_it_off_clears_it() {
    let mut stage = stage("Light Particle");
    stage.show(Some(seen(HOME + Point::new(80., 0.))), Duration::ZERO);
    stage.choose(OFF, false);
    assert!(stage.shapes().is_empty());
}

#[test]
fn a_faster_display_does_not_speed_it_up() {
    for name in names() {
        let after = |frames: u32| {
            let mut stage = stage(name);
            stage.show(Some(seen(HOME + Point::new(120., 0.))), Duration::ZERO);
            let second = Duration::from_millis(100);
            (1..=frames).for_each(|n| stage.advance(second * n / frames));
            center(&stage.shapes())
        };
        assert!((after(6) - after(24)).length() < 0.5, "{name}");
    }
}

#[test]
fn a_long_jump_joins_both_ends_with_lightning() {
    let far = HOME + Point::new(300., 200.);
    let joined = |to| {
        let mut stage = stage("Cyber Trace");
        stage.show(Some(seen(to)), Duration::ZERO);
        stage.shapes().iter().any(|shape| match shape {
            Shape::Stroke { points, .. } => {
                let near = |a: Point, b| (a - b).length() < 0.1;
                near(points[0], HOME) && points.last().is_some_and(|p| near(*p, to))
            }
            _ => false,
        })
    };
    assert!(joined(far));
    assert!(!joined(HOME + Point::new(9., 0.)));
}

#[test]
fn held_keys_throw_fewer_sparks() {
    let mut calm = stage("Cyber Trace");
    calm.show(Some(seen(HOME + Point::new(9., 0.))), Duration::ZERO);
    let first = calm.shapes().len();
    let mut now = Duration::ZERO;
    for n in 2..40u8 {
        now = run(&mut calm, now, 2);
        calm.show(Some(seen(HOME + Point::new(9. * f32::from(n), 0.))), now);
    }
    assert!(calm.shapes().len() < first * 2);
}

proptest! {
    /// どんなに速く動かしても、出し過ぎず、おかしな数にもならず、いつか静まる。
    #[test]
    fn it_stays_small_and_settles(
        name in prop::sample::select(names().collect::<Vec<_>>()),
        moves in prop::collection::vec((0f32..800., 0f32..600., -900f32..900., 0u32..200), 1..60),
    ) {
        let mut stage: Stage<u32> = stage(name);
        let mut now = Duration::ZERO;
        for (x, y, shift, wait) in moves {
            now += ticks(wait);
            let shift = Point::new(0., shift);
            stage.show(Some(Seen { shift, ..seen(Point::new(x, y)) }), now);
            let shapes = stage.shapes();
            prop_assert!(shapes.len() <= PARTICLES_MAX * 2);
            prop_assert!(points(&shapes).iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        }
        let now = run(&mut stage, now, 1200);
        prop_assert!(is_resting(stage.next(now)));
        prop_assert_eq!(scene().line_height, 20.);
    }
}
