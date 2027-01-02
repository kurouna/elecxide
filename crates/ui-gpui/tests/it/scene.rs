//! 手前に重なるものと、その後ろ。

use editor::{Action, Axis, Border, BorderId, Cells, CodeFrame, Edge, Frame, Rect};
use testkit::Harness;
use ui_gpui::layout::geometry::{Geometry, Hit, Pointer};
use ui_gpui::layout::scene::Scene;

const CELLS: Cells = Cells { tab_width: 4 };

fn scene(frame: &Frame, popup: Option<Rect>) -> Scene<'_> {
    let geometry = Geometry { width: 200., height: 200., tab_scroll: 0. };
    Scene { geometry, frame, measure: &CELLS, popup }
}

/// 点のうち、いちばん手前のポインタの形。
fn shape(scene: &Scene<'_>, (x, y): (f32, f32)) -> Option<Pointer> {
    let is_in = |r: &Rect| (r.x..r.x + r.width).contains(&x) && (r.y..r.y + r.height).contains(&y);
    scene.pointers(false).into_iter().rfind(|(r, _)| is_in(r)).map(|(_, shape)| shape)
}

/// カーソルのそばの候補の上では、押しても、後ろの本文にも、リンクにも、サイドバーにも、境目にも届かない。
#[test]
fn nothing_behind_the_popup_is_reached() {
    let mut h = Harness::new("|a");
    h.command("toggle-workspace-sidebar");
    let mut f = h.frame();
    let list = f.windows.iter().find(|w| w.is_list).expect("a list").clone();
    let rect = Rect { x: list.body.x + 5., y: 0., width: 1., height: list.body.height };
    f.borders.push(Border { id: BorderId::Dock(Edge::Left), axis: Axis::Row, rect });
    let all = Rect { x: 0., y: 0., width: 200., height: 200. };
    let (open, covered) = (scene(&f, None), scene(&f, Some(all)));
    let (mut hits, mut pointed) = (0, 0);
    for at in (0..80).flat_map(|x| (0..25).map(move |y| (x as f32 + 0.5, y as f32 + 0.5))) {
        hits += usize::from(open.hit(at).is_some());
        pointed += usize::from(open.pointed(at).is_some());
        assert_eq!((covered.hit(at), covered.pointed(at), covered.code(at)), (None, None, None), "{at:?}");
        assert!(covered.pane(at).is_none() && (open.pane(at).is_some() || open.hit(at).is_none()), "{at:?}");
        assert_eq!(shape(&covered, at), Some(Pointer::Plain), "{at:?}");
    }
    assert!(hits > 0 && pointed > 0, "試験になっていない");
}

/// 写すボタンを出すのは、コードが見えている所だけ。候補の一覧や境目が手前にあれば、出さない。
#[test]
fn code_behind_something_is_not_pointed() {
    let mut f = Harness::new("|code\ncode\n").frame();
    f.windows[0].codes = vec![CodeFrame { rows: 0..2, action: Action::CopyCode(0), is_copied: false }];
    let w = &f.windows[0];
    let at = (w.rect.x + w.gutter + 1.5, w.body.y + w.edge + w.line_height / 2.);
    assert_eq!(scene(&f, None).code(at), Some((w.id, 0)));
    assert!(matches!(scene(&f, None).hit(at), Some(Hit::Text(_))));
    let here = Rect { x: at.0 - 0.5, y: at.1 - 0.5, width: 1., height: 1. };
    assert_eq!(scene(&f, Some(here)).code(at), None);
    let mut bordered = f.clone();
    bordered.borders = vec![Border { id: BorderId::Dock(Edge::Left), axis: Axis::Row, rect: here }];
    assert_eq!(scene(&bordered, None).code(at), None);
}
