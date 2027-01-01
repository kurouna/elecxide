//! 点滅と、滑らかな移動。

use std::time::Duration;

use constants::effects::{BLINK_COUNT, BLINK_HALF};
use effects::{Choice, Next, OFF, Point, Scene, Seen, Stage};
use proptest::prelude::*;

use crate::{HOME, seen, stage};

fn is_on(stage: &Stage<u32>, now: Duration) -> bool {
    stage.caret(now).expect("カーソル").is_on
}

#[test]
fn it_starts_lit_and_alternates() {
    let stage = stage("off");
    assert!(is_on(&stage, Duration::ZERO));
    assert!(is_on(&stage, BLINK_HALF - Duration::from_millis(1)));
    assert!(!is_on(&stage, BLINK_HALF));
    assert!(is_on(&stage, BLINK_HALF * 2));
}

#[test]
fn it_wakes_only_when_the_look_changes() {
    let stage = stage("off");
    let early = Duration::from_millis(100);
    assert_eq!(stage.next(early), Next::After(BLINK_HALF - early));
    assert_eq!(stage.next(BLINK_HALF), Next::After(BLINK_HALF));
}

#[test]
fn it_rests_lit_after_enough_blinks() {
    let stage = stage("off");
    let end = BLINK_HALF * 2 * BLINK_COUNT;
    assert!(!is_on(&stage, end - Duration::from_millis(1)));
    assert!(is_on(&stage, end));
    assert_eq!(stage.next(end), Next::Stop);
}

#[test]
fn any_input_lights_it_again() {
    let mut stage = stage("off");
    let later = BLINK_HALF * 2 * BLINK_COUNT + BLINK_HALF;
    let dark = BLINK_HALF * 3 / 2;
    stage.show(Some(seen(HOME)), dark);
    assert!(!is_on(&stage, dark), "裏の返事で描き直しても、点滅は乱れない");
    // 動かなくても、打てば点き直す
    stage.touch(later);
    assert!(is_on(&stage, later));
    assert_eq!(stage.next(later), Next::After(BLINK_HALF));
}

#[test]
fn no_caret_needs_no_frames() {
    let mut stage = stage("off");
    stage.show(Some(Seen { caret: None, ..seen(HOME) }), Duration::ZERO);
    assert_eq!(stage.caret(Duration::ZERO), None);
    assert_eq!(stage.next(Duration::ZERO), Next::Stop);
    stage.show(None, Duration::ZERO);
    assert_eq!(stage.next(Duration::ZERO), Next::Stop);
}

/// 滑らかに動くようにして、`HOME` に置く。
fn smooth() -> Stage<u32> {
    let mut stage = stage("off");
    stage.choose(Choice { name: OFF, cat: 1, is_smooth: true });
    stage
}

fn at(stage: &Stage<u32>, now: Duration) -> Point {
    stage.caret(now).expect("カーソル").at
}

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// 動き始めてから、止まるまでの上限。
const SETTLED: Duration = ms(250);

#[test]
fn it_glides_only_when_asked() {
    let to = HOME + Point::new(40., 0.);
    let now = Duration::from_secs(1);
    let mut stage = stage("off");
    stage.show(Some(seen(to)), now);
    assert_eq!(at(&stage, now), to);

    stage.show(Some(seen(HOME)), now);
    stage.choose(Choice { name: OFF, cat: 1, is_smooth: true });
    stage.show(Some(seen(to)), now);
    assert_eq!((at(&stage, now), stage.next(now)), (HOME, Next::Frame));
    let soon = at(&stage, now + ms(20));
    assert!(soon.x > HOME.x && soon.x < to.x);
    assert_eq!(at(&stage, now + SETTLED), to);
    assert_ne!(stage.next(now + SETTLED), Next::Frame, "着いたら描き直さない");
}

/// elecxzy の `cubic-bezier(0.18, 0.89, 0.32, 1.28)`。
fn bounce(passed: f32) -> f32 {
    let curve = |s: f32, a: f32, b: f32| {
        let rest = 1. - s;
        3. * rest * rest * s * a + 3. * rest * s * s * b + s * s * s
    };
    let (mut low, mut high) = (0., 1.);
    for _ in 0..30 {
        let middle = f32::midpoint(low, high);
        if curve(middle, 0.18, 0.32) < passed { low = middle } else { high = middle }
    }
    curve(low, 0.89, 1.28)
}

/// 止まっている所からの動きは、elecxzy と同じに、少し行き過ぎて戻る。
#[test]
fn it_bounces_like_elecxzy() {
    for to in [Point::new(9., 0.), Point::new(0., 20.), Point::new(-60., 30.)] {
        let mut stage = smooth();
        stage.show(Some(seen(HOME + to)), Duration::ZERO);
        let went = |n| {
            let by = at(&stage, ms(n)) - HOME;
            (by.x * to.x + by.y * to.y) / to.length().powi(2)
        };
        for n in 0..=100 {
            let (here, there) = (went(n), bounce(n as f32 / 100.));
            assert!((here - there).abs() < 0.09, "{to:?} {n} ms: {here} と {there}");
        }
        let (peak, far) = (0..250).map(|n| (n, went(n))).max_by(|a, b| a.1.total_cmp(&b.1)).expect("max");
        assert!((55..70).contains(&peak) && (far - 1.09).abs() < 0.01, "{to:?}: {peak} ms で {far}");
    }
}

/// 割合のままだと、遠くへ飛んだときに何行も行き過ぎる。
#[test]
fn it_never_passes_the_place_by_much_more_than_a_line() {
    let mut wide = crate::scene();
    wide.pane.width = 4000.;
    for far in [100., 180., 300., 700., 2000.] {
        let mut stage = smooth();
        let to = HOME + Point::new(far, 0.);
        stage.show(Some(Seen { scene: wide, ..seen(to) }), Duration::ZERO);
        let passed = (0..250).map(|n| at(&stage, ms(n)).x - HOME.x - far).fold(0., f32::max);
        assert!(passed > 1. && passed <= crate::scene().line_height * 1.1, "{far}: {passed}");
        assert_eq!(at(&stage, SETTLED).x, HOME.x + far);
    }
}

/// 行頭や画面の端へ飛んだときに、行き過ぎて見えなくならない。
#[test]
fn it_stays_in_sight_at_the_edges() {
    let Scene { pane, line_height, .. } = crate::scene();
    let half = line_height / 2.;
    let (right, bottom) = (pane.x + pane.width, pane.y + pane.height);
    for to in [(4., 100.), (100., half), (right - half, 100.), (100., bottom - half), (4., bottom - 3.)] {
        let (mut stage, to) = (smooth(), Point::new(to.0, to.1));
        stage.show(Some(seen(Point::new(400., 300.))), Duration::ZERO);
        let start = SETTLED;
        stage.show(Some(seen(to)), start);
        for n in 0..250 {
            let Point { x, y } = at(&stage, start + ms(n));
            let is_in =
                x >= pane.x && x <= right - half && y >= pane.y + half && y <= to.y.max(bottom - half);
            assert!(is_in, "{to:?} {n} ms: {x} {y}");
        }
        assert_eq!(at(&stage, start + SETTLED), to);
    }
}

/// 押し続けている間、つかえも戻りもせずに進む。
#[test]
fn a_held_key_moves_it_smoothly() {
    let (mut stage, mut x, mut shown) = (smooth(), HOME.x, HOME.x);
    let mut steps = Vec::new();
    for n in 0..990 {
        if n % 33 == 0 {
            x += 9.;
            stage.show(Some(seen(Point::new(x, HOME.y))), ms(n));
        }
        let now = at(&stage, ms(n)).x;
        steps.push(now - shown);
        shown = now;
    }
    let (slow, fast) = steps[330..].iter().fold((f32::MAX, f32::MIN), |(a, b), s| (a.min(*s), b.max(*s)));
    // 1 ms に進む量。ならすと 9 / 33 = 0.27。勢いまで引き継ぐと 0.43 になる
    assert!(slow > 0.1 && fast < 0.4, "{slow} から {fast}");
    assert!(x - shown < 18., "置いて行かれない: {}", x - shown);
}

/// 画面の端で打って本文が送られても、画面の上の同じ所に留まる。本文に合わせて跳ねない。
#[test]
fn it_stays_put_while_the_text_scrolls_under_it() {
    let mut stage = smooth();
    let now = Duration::from_secs(1);
    stage.show(Some(Seen { shift: Point::new(0., -20.), ..seen(HOME) }), now);
    assert_eq!(at(&stage, now), HOME);
    assert_ne!(stage.next(now), Next::Frame);
    // 改行なら、横にだけ動く
    let start = Point::new(10., HOME.y);
    stage.show(Some(Seen { shift: Point::new(0., -20.), ..seen(start) }), now);
    assert!((0..250).all(|n| (at(&stage, now + ms(n)).y - HOME.y).abs() < 0.01));
}

/// ペインごと動いたら、一緒に動く。滑るのは、ペインの中で動いた分だけ。
#[test]
fn it_goes_along_with_its_pane() {
    let pane_at = |x, y| {
        let mut scene = crate::scene();
        (scene.pane.x, scene.pane.y) = (x, y);
        scene
    };
    let (mut stage, now) = (smooth(), Duration::from_secs(1));
    let (was, down) = (HOME + Point::new(400., 30.), Point::new(0., 20.));
    stage.show(Some(Seen { scene: pane_at(400., 30.), ..seen(was) }), now);
    let now = now + SETTLED;
    let shift = Point::new(-400., -30.);
    stage.show(Some(Seen { scene: pane_at(0., 0.), shift, ..seen(HOME + down) }), now);
    assert_eq!(at(&stage, now), HOME);
    assert_eq!(at(&stage, now + SETTLED), HOME + down);
}

/// 描く所がほとんど無くても、落ちずに着く。
#[test]
fn a_pane_without_room_does_no_harm() {
    for (size, line_height) in [(0., 0.), (5., 20.), (800., 0.)] {
        let mut scene = crate::scene();
        (scene.pane.width, scene.pane.height, scene.line_height) = (size, size, line_height);
        let mut stage = smooth();
        for to in [Point::new(3., 3.), Point::new(1e9, -1e9), Point::new(f32::INFINITY, 0.), HOME] {
            stage.show(Some(Seen { scene, ..seen(to) }), Duration::ZERO);
            stage.caret(ms(10)).expect("カーソル");
            assert_eq!(at(&stage, Duration::from_secs(5)), to);
        }
    }
}

/// カーソルを置いたまま画面だけを送れば、本文と一緒に動く。滑っている途中でも同じ。
#[test]
fn scrolling_does_not_glide() {
    let mut stage = smooth();
    let (up, now) = (Point::new(0., -60.), Duration::from_secs(1));
    stage.show(Some(Seen { shift: up, ..seen(HOME + up) }), now);
    assert_eq!(at(&stage, now), HOME + up);

    let to = HOME + up + Point::new(100., 0.);
    stage.show(Some(seen(to)), now);
    let soon = now + ms(20);
    let before = at(&stage, soon);
    stage.show(Some(Seen { shift: up, ..seen(to + up) }), soon);
    assert!((at(&stage, soon) - before - up).length() < 0.01);
}

/// 見えていなかったカーソルは、出て来た所にいきなり置く。
#[test]
fn it_does_not_glide_in_from_out_of_sight() {
    let mut stage = smooth();
    let (away, now) = (Point::new(0., -900.), Duration::from_secs(1));
    stage.show(Some(Seen { caret: None, shift: away, ..seen(HOME) }), now);
    let back = HOME + Point::new(30., 0.);
    stage.show(Some(seen(back)), now);
    assert_eq!(at(&stage, now), back);
}

/// ほかのウィンドウに移ったら描き直さないので、途中の所に残さない。
#[test]
fn it_is_put_in_its_place_when_drawing_stops() {
    let (mut stage, to) = (smooth(), HOME + Point::new(200., 0.));
    stage.show(Some(seen(to)), Duration::ZERO);
    stage.rest();
    assert_eq!(at(&stage, ms(10)), to);
}

proptest! {
    /// どこへ、いつ動かしても、見えている所から動き出し、必ず着いて止まる。
    #[test]
    fn it_always_starts_from_where_it_is_seen(
        moves in prop::collection::vec((0_u64..120, 0_f32..790., 10_f32..590.), 1..20),
    ) {
        let (mut stage, mut now) = (smooth(), Duration::ZERO);
        for (wait, x, y) in moves {
            now += ms(wait);
            let (before, to) = (at(&stage, now), Point::new(x, y));
            stage.show(Some(seen(to)), now);
            // これより小さなずれは、動いたと見なさずに置き直す
            prop_assert!((at(&stage, now) - before).length() <= 0.51);
            prop_assert_eq!(at(&stage, now + ms(500)), to);
            prop_assert_ne!(stage.next(now + ms(500)), Next::Frame);
        }
    }
}

/// 滑っている途中で移っても、前のバッファでのずれを持ち込まない。
#[test]
fn another_buffer_does_not_glide() {
    let mut stage = smooth();
    let (to, now) = (Point::new(300., 300.), Duration::from_secs(1));
    stage.show(Some(seen(HOME + Point::new(200., 0.))), now);
    stage.show(Some(Seen { key: 2, ..seen(to) }), now);
    assert_eq!(at(&stage, now), to);
}
