//! 元: elecxzy `electron/main/windowBounds.test.ts`、`WindowState.test.ts`

use editor::Rect;
use host::placement::{Placement, Screen};
use proptest::prelude::*;
use serde_json::{Value, json};

const MAIN: Rect = Rect { x: 0., y: 0., width: 1920., height: 1040. };
const LEFT: Rect = Rect { x: -1280., y: 100., width: 1280., height: 984. };

fn screens() -> Vec<Screen> {
    [("main", MAIN), ("left", LEFT)].map(|(name, area)| Screen { name: Some(name.into()), area }).into()
}

fn placed(screen: &str, x: f32, y: f32, width: f32, height: f32) -> Placement {
    Placement { screen: Some(screen.into()), area: Rect { x, y, width, height }, is_maximized: false }
}

fn on(saved: &Placement, screens: &[Screen]) -> Option<(usize, Rect)> {
    Placement::on(Some(saved), screens)
}

#[test]
fn it_comes_back_where_it_was() {
    for saved in [
        placed("main", 100., 50., 800., 600.),
        placed("left", -1200., 100., 700., 900.),
        // 端から少しはみ出していてもよい
        placed("main", -200., 0., 800., 1040.),
    ] {
        let index = usize::from(saved.screen.as_deref() == Some("left"));
        assert_eq!(on(&saved, &screens()), Some((index, saved.area)));
    }
}

#[test]
fn it_opens_in_the_middle_when_the_place_is_gone() {
    let middle =
        |width, height| Rect { x: (MAIN.width - width) / 2., y: (MAIN.height - height) / 2., width, height };
    assert_eq!(Placement::on(None, &screens()), Some((0, middle(1000., 750.))), "初めて");
    let on_left = placed("left", -1200., 100., 700., 900.);
    assert_eq!(on(&on_left, &screens()[..1]), Some((0, middle(700., 900.))), "外した画面");
    // 座標が同じでも、ほかの画面の座標なら当てにしない
    let gone = placed("gone", 100., 50., 800., 600.);
    assert_eq!(on(&gone, &screens()), Some((0, middle(800., 600.))));
    for (x, y) in [(5000., 0.), (0., 5000.), (-5000., 0.), (0., -100.)] {
        assert_eq!(on(&placed("main", x, y, 800., 600.), &screens()), Some((0, middle(800., 600.))));
    }
    // 同じ画面の解像度が下がった。真ん中が見えていても、はみ出す大きさでは開かない
    let wide = placed("left", -1280., 100., 2000., 1200.);
    assert_eq!(on(&wide, &screens()), Some((1, LEFT)));
    let huge = placed("left", 9000., 0., 5000., 5000.);
    assert_eq!(on(&huge, &screens()), Some((1, LEFT)), "狭くなった画面には、収める");
    assert_eq!(on(&huge, &[]), None);
}

#[test]
fn what_cannot_be_a_place_is_ignored() {
    let area = json!({ "x": 1, "y": 2.5, "width": 800, "height": 600 });
    let read = Placement::read(&area).expect("a place");
    assert_eq!((read.screen, read.is_maximized), (None, false));
    for (key, value) in
        [("x", json!("1")), ("y", Value::Null), ("width", json!({})), ("height", json!(1e300))]
    {
        let mut broken = area.clone();
        broken[key] = value;
        assert_eq!(Placement::read(&broken), None, "{key}");
    }
    assert_eq!(Placement::read(&json!([1, 2])), None);
}

proptest! {
    #[test]
    fn it_is_always_within_reach(
        name in prop::sample::select(vec!["main", "left", "gone"]),
        area in (-1e5f32..1e5, -1e5f32..1e5, -10f32..1e5, -10f32..1e5),
        is_maximized: bool,
    ) {
        let saved = Placement { is_maximized, ..placed(name, area.0, area.1, area.2, area.3) };
        prop_assert_eq!(Placement::read(&saved.write()), Some(saved.clone()));
        let (index, at) = on(&saved, &screens()).expect("a screen");
        let screen = &screens()[index].area;
        prop_assert!(at.width >= 300. && at.height >= 200., "{at:?}");
        prop_assert!(at.width <= screen.width && at.height <= screen.height, "{at:?}");
        prop_assert!(at.y >= screen.y && at.y < screen.y + screen.height, "{at:?}");
        let middle = at.x + at.width / 2.;
        prop_assert!(middle >= screen.x && middle <= screen.x + screen.width, "{at:?}");
    }
}
