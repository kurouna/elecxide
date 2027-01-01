//! どの演出にも通じる決まり。

use std::time::Duration;

use effects::{CATS, Choice, ELENYAN, Next, OFF, Point, Scene, Seen, Shape, Stage};
use proptest::prelude::*;
use style::Color;

use crate::{HOME, center, is_resting, points, run, scene, seen, stage, stage_with, ticks};

/// 1 コマに描く図形の数の上限。
const SHAPES_MAX: usize = 1000;
const POINTS_MAX: usize = 20_000;
/// 押しっぱなしのときの上限。
const HELD_MAX: usize = 90;

/// 動くもの。エレニャンは、猫ごとに。
fn all() -> impl Iterator<Item = (&'static str, usize)> {
    let cats = |name| 1..=if name == ELENYAN { CATS } else { 1 };
    effects::names().filter(|name| *name != OFF).flat_map(move |name| cats(name).map(move |cat| (name, cat)))
}

/// 動いたときだけ何かを出すもの。
fn brief() -> impl Iterator<Item = &'static str> {
    effects::names().filter(|name| ![OFF, ELENYAN].contains(name))
}

/// 動いてすぐの `count` コマで、いちばん多いときの図形の数。
fn busiest(name: &str, to: Point, count: u32) -> usize {
    let mut stage = stage(name);
    stage.show(Some(seen(to)), Duration::ZERO);
    (1..=count).map(|n| (stage.advance(ticks(n)), stage.shapes().len()).1).max().unwrap_or(0)
}

#[test]
fn unknown_names_show_nothing() {
    let mut stage = stage("Prismatic Supernova");
    stage.show(Some(seen(HOME + Point::new(50., 0.))), ticks(1));
    assert!(stage.shapes().is_empty());
}

#[test]
fn moving_starts_it_and_it_comes_to_rest() {
    for (name, cat) in all() {
        let mut stage = stage_with(name, cat);
        let now = run(&mut stage, Duration::ZERO, 2);
        assert!(is_resting(stage.next(now)), "{name}");
        stage.show(Some(seen(HOME + Point::new(120., 0.))), now);
        assert_eq!(stage.next(now), Next::Frame, "{name}");
        assert!(!stage.shapes().is_empty(), "{name}");
        let now = run(&mut stage, now, 300);
        assert!(is_resting(stage.next(now)), "{name}");
    }
}

/// 描く所も行の高さもほとんど無くても、どれも落ちず、止まらず、数にならないものを描かない。
#[test]
fn a_pane_without_room_does_no_harm() {
    for (name, cat) in all().chain([(OFF, 1)]) {
        for (size, line_height) in [(0., 0.), (5., 20.), (800., 0.), (800., -3.), (800., f32::NAN)] {
            let mut scene = scene();
            (scene.pane.width, scene.pane.height, scene.line_height) = (size, size, line_height);
            let (mut stage, mut now) = (Stage::default(), Duration::ZERO);
            stage.choose(Choice { name, cat, is_smooth: true });
            for to in [HOME, Point::new(3., 3.), Point::new(1e9, -1e9), Point::new(f32::INFINITY, 0.), HOME] {
                stage.show(Some(Seen { scene, ..seen(to) }), now);
                stage.caret(now).expect("カーソル");
                for _ in 0..4 {
                    now = run(&mut stage, now, 5);
                    let shapes = stage.shapes();
                    let is_number = points(&shapes).iter().all(|p| p.x.is_finite() && p.y.is_finite());
                    assert!(is_number, "{name} {cat}: {size} {line_height} {to:?}");
                    assert!(shapes.len() <= SHAPES_MAX, "{name} {cat}");
                }
                now += Duration::from_secs(5);
                assert_eq!(stage.caret(now).expect("カーソル").at, to);
            }
        }
    }
}

/// カーソルが画面の外へ送られても、出ているものは消えず、描いてよい所も分かる。
#[test]
fn it_goes_on_while_the_caret_is_out_of_sight() {
    for (name, cat) in all() {
        let mut stage = stage_with(name, cat);
        let now = run(&mut stage, Duration::ZERO, 2);
        stage.show(Some(seen(HOME + Point::new(120., 0.))), now);
        let now = run(&mut stage, now, 3);
        let by = Point::new(0., -60.);
        stage.show(Some(Seen { caret: None, shift: by, ..seen(HOME) }), now);
        assert!(!stage.shapes().is_empty(), "{name}");
        assert_eq!(stage.pane(), Some(scene().pane), "{name}");
    }
    let mut stage = stage(OFF);
    stage.show(None, Duration::ZERO);
    assert_eq!(stage.pane(), None);
}

/// 途中で PC が眠っても、起きたときに何時間分も動かさない。
#[test]
fn a_long_sleep_costs_nothing() {
    for (name, cat) in all() {
        let mut stage = stage_with(name, cat);
        stage.show(Some(seen(HOME + Point::new(120., 0.))), Duration::ZERO);
        let later = Duration::from_secs(100 * 3600);
        stopwatch::within(Duration::from_secs(1), || stage.advance(later));
        let now = run(&mut stage, later, 300);
        assert!(is_resting(stage.next(now)), "{name}");
    }
}

#[test]
fn staying_put_starts_nothing() {
    for name in brief() {
        let mut stage = stage(name);
        stage.show(Some(seen(HOME)), ticks(5));
        assert!(stage.shapes().is_empty(), "{name}");
    }
}

#[test]
fn scrolling_carries_everything_along() {
    for (name, cat) in all() {
        let mut stage = stage_with(name, cat);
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
    for name in brief() {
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
    stage.choose(Choice { name: OFF, cat: 1, is_smooth: false });
    assert!(stage.shapes().is_empty());
}

#[test]
fn a_faster_display_does_not_speed_it_up() {
    for (name, cat) in all() {
        let after = |frames: u32| {
            let mut stage = stage_with(name, cat);
            stage.show(Some(seen(HOME + Point::new(120., 0.))), Duration::ZERO);
            let second = Duration::from_millis(100);
            (1..=frames).for_each(|n| stage.advance(second * n / frames));
            center(&stage.shapes())
        };
        assert!((after(6) - after(24)).length() < 0.5, "{name}");
    }
}

#[test]
fn the_names_are_those_of_elecxzy() {
    let names: Vec<_> = effects::names().collect();
    let those = [
        "off",
        "Light Particle",
        "Cyber Trace",
        "Prismatic Nova",
        "Arcane Sigil",
        "Inferno Flame",
        "Phantom Merge",
        "Rubber Slime",
        "Quantum Tunnel",
        "Kawaii Shower",
        "Elenyan",
    ];
    assert_eq!(names, those);
}

/// 1 文字ずつ動くときは控えめで、跳んだときに派手になる。
#[test]
fn a_jump_shows_more_than_a_step() {
    for name in brief() {
        let step = busiest(name, HOME + Point::new(9., 0.), 30);
        let jump = busiest(name, HOME + Point::new(300., 200.), 30);
        assert!(step > 0 && step < jump, "{name}: {step} と {jump}");
    }
}

/// 何かが出てから消えるまで、長くても 2 秒。次の打鍵のときに、前のものが残り続けない。
#[test]
fn nothing_stays_long() {
    for name in brief() {
        let mut stage = stage(name);
        stage.show(Some(seen(HOME + Point::new(300., 200.))), Duration::ZERO);
        run(&mut stage, Duration::ZERO, 120);
        assert!(stage.shapes().is_empty(), "{name}");
    }
}

/// 押しっぱなしにしても、出るものが溜まって本文を隠さない。
#[test]
fn a_held_key_does_not_pile_up() {
    for name in brief() {
        let mut stage = stage(name);
        let mut now = Duration::ZERO;
        for n in 1..80_u8 {
            stage.show(Some(seen(HOME + Point::new(9. * f32::from(n), 0.))), now);
            now = run(&mut stage, now, 2);
            // 初めの何文字かは、まだ押しっぱなしと分からない
            assert!(n < 30 || stage.shapes().len() <= HELD_MAX, "{name}: {}", stage.shapes().len());
        }
    }
}

/// 大きな文字では、演出も大きい。
#[test]
fn it_grows_with_the_text() {
    for name in brief() {
        let reach = |line_height: f32| {
            let mut stage = Stage::default();
            stage.choose(Choice { name, cat: 1, is_smooth: false });
            let at = |p| Some(Seen { scene: Scene { line_height, ..scene() }, ..seen(p) });
            let home = Point::new(400., 300.);
            stage.show(at(home), Duration::ZERO);
            let to = home + Point::new(line_height / 2., 0.);
            stage.show(at(to), Duration::ZERO);
            let far = |shapes: &[Shape]| points(shapes).iter().map(|p| (*p - to).length()).fold(0., f32::max);
            (1..30).map(|n| (stage.advance(ticks(n)), far(&stage.shapes())).1).fold(0., f32::max)
        };
        assert!(reach(60.) > reach(20.) * 1.8, "{name}: {} と {}", reach(60.), reach(20.));
    }
}

/// 明るい地では、濃い色にする。
#[test]
fn the_colors_follow_the_background() {
    for name in brief() {
        let colors = |background| {
            let mut stage = Stage::default();
            stage.choose(Choice { name, cat: 1, is_smooth: false });
            let at = |p| Some(Seen { scene: Scene { background, ..scene() }, ..seen(p) });
            stage.show(at(HOME), Duration::ZERO);
            stage.show(at(HOME + Point::new(9., 0.)), Duration::ZERO);
            run(&mut stage, Duration::ZERO, 8);
            format!("{:?}", stage.shapes())
        };
        assert_ne!(colors(Color(0x1020_30ff)), colors(Color(0xfafa_faff)), "{name}");
    }
}

#[test]
fn a_long_jump_joins_both_ends_with_lightning() {
    let to = HOME + Point::new(300., 200.);
    let mut stage = stage("Cyber Trace");
    stage.show(Some(seen(to)), Duration::ZERO);
    let near = |a: Point, b| (a - b).length() < 0.1;
    assert!(stage.shapes().iter().any(|shape| match shape {
        Shape::Stroke { points, .. } => {
            near(points[0], HOME) && points.last().is_some_and(|p| near(*p, to))
        }
        _ => false,
    }));
}

/// スライムの輪郭の数。
fn bodies(stage: &Stage<u32>) -> usize {
    stage.shapes().iter().filter(|s| matches!(s, Shape::Shade { .. })).count()
}

#[test]
fn the_slime_gathers_into_one_round_body() {
    let mut stage = stage("Rubber Slime");
    let to = HOME + Point::new(200., 0.);
    stage.show(Some(seen(to)), Duration::ZERO);
    let wide = |stage: &Stage<u32>| {
        let xs = stage.shapes().into_iter().filter_map(|s| match s {
            Shape::Shade { points, .. } => Some(points),
            _ => None,
        });
        let xs: Vec<_> = xs.flatten().map(|p| p.x).collect();
        xs.iter().fold(f32::MIN, |a, b| a.max(*b)) - xs.iter().fold(f32::MAX, |a, b| a.min(*b))
    };
    let now = run(&mut stage, Duration::ZERO, 5);
    assert!(wide(&stage) > 100., "跳べば伸びる");
    let now = run(&mut stage, now, 30);
    assert_eq!(bodies(&stage), 1);
    assert!(wide(&stage) < 24., "着けば丸くなる");
    assert!((center(&stage.shapes()) - to).length() < 10.);
    // 続けて動いても、体は増えない
    stage.show(Some(seen(to + Point::new(9., 0.))), now);
    run(&mut stage, now, 2);
    assert_eq!(bodies(&stage), 1);
}

/// 100 万行先へ跳んでも、見える所で起こり、手間も増えない。
#[test]
fn a_jump_over_a_huge_file_happens_in_sight() {
    for name in brief() {
        let mut stage = stage(name);
        let shift = Point::new(0., -2e7);
        stage.show(Some(Seen { shift, ..seen(HOME + Point::new(60., 300.)) }), Duration::ZERO);
        for n in 1..40 {
            stage.advance(ticks(n));
            let all = points(&stage.shapes());
            assert!(all.iter().all(|p| p.y > -1200.), "{name}");
            assert!(all.len() < POINTS_MAX, "{name}: {}", all.len());
        }
    }
}

#[test]
fn the_latest_move_is_shown_even_in_a_crowd() {
    let mut stage = stage("Light Particle");
    let mut now = Duration::ZERO;
    for n in 0..40_u8 {
        let to = Point::new(if n.is_multiple_of(2) { 700. } else { 50. }, 300.);
        now = run(&mut stage, now, 8);
        stage.show(Some(seen(to)), now);
        now = run(&mut stage, now, 2);
        // 彗星の尾だけが、色の移り変わる面
        assert!(stage.shapes().iter().any(|s| matches!(s, Shape::Shade { .. })), "{n}");
    }
}

#[test]
fn another_window_lets_it_finish_but_no_more() {
    let mut stage = stage("Arcane Sigil");
    stage.show(Some(seen(HOME + Point::new(300., 200.))), Duration::ZERO);
    assert_eq!(stage.next_unwatched(), Next::Frame);
    run(&mut stage, Duration::ZERO, 120);
    assert!(stage.shapes().is_empty());
    assert_eq!(stage.next_unwatched(), Next::Stop);
}

/// 読むために本文を送り、打って一度に戻る。カーソルは跳んでいないので、跳んだときのものは出ない。
#[test]
fn coming_back_from_reading_is_not_a_jump() {
    for name in brief() {
        let drawn = |away: u16| {
            let mut stage = stage(name);
            for _ in 0..away {
                let gone = Seen { caret: None, shift: Point::new(0., -60.), ..seen(HOME) };
                stage.show(Some(gone), Duration::ZERO);
            }
            let shift = Point::new(0., 60. * f32::from(away));
            stage.show(Some(Seen { shift, ..seen(HOME) }), Duration::ZERO);
            assert!(stage.shapes().is_empty(), "{name}: 戻っただけ");
            stage.show(Some(seen(HOME + Point::new(9., 0.))), Duration::ZERO);
            run(&mut stage, Duration::ZERO, 3);
            stage.shapes().len()
        };
        assert_eq!(drawn(100), drawn(0), "{name}");
    }
}

proptest! {
    /// どんなに速く動かしても、出し過ぎず、おかしな数にもならず、いつか静まる。
    #[test]
    fn it_stays_small_and_settles(
        (name, cat) in prop::sample::select(all().collect::<Vec<_>>()),
        moves in prop::collection::vec((0f32..800., 0f32..600., prop_oneof![-900f32..900., -1e8f32..1e8], 0u32..200), 1..60),
    ) {
        let mut stage: Stage<u32> = stage_with(name, cat);
        let mut now = Duration::ZERO;
        for (x, y, shift, wait) in moves {
            now += ticks(wait);
            let shift = Point::new(0., shift);
            stage.show(Some(Seen { shift, ..seen(Point::new(x, y)) }), now);
            let shapes = stage.shapes();
            prop_assert!(shapes.len() <= SHAPES_MAX, "{}", shapes.len());
            prop_assert!(points(&shapes).len() <= POINTS_MAX, "{}", points(&shapes).len());
            prop_assert!(points(&shapes).iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        }
        let now = run(&mut stage, now, 1200);
        prop_assert!(is_resting(stage.next(now)));
    }
}
