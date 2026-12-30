//! 元: elecxzy `utils/{editorGeometry,scrollbar}.test.ts`

use editor::{Bottom, Cells, Cursor, Frame, ModeLine, Rect, Row, WindowFrame, WindowId};
use ui_gpui::geometry::{Geometry, Hit};

const G: Geometry = Geometry { height: 120., line_height: 10. };
const CELLS: Cells = Cells { tab_width: 4 };

fn frame(scroll: Option<(f64, f64)>) -> Frame {
    let row = |line, text: &str| Row { line, text: text.into(), ..Row::default() };
    let window = WindowFrame {
        id: WindowId(7),
        is_active: true,
        rect: Rect { x: 0., y: 0., width: 100., height: 110. },
        gutter: 5.,
        rows: vec![row(3, "abc"), row(4, "あいう")],
        hidden: 0.5,
        cursor: Some(Cursor { row: 1, byte: 3 }),
        mode_line: ModeLine {
            name: String::new(),
            is_modified: false,
            is_read_only: false,
            line: 1,
            column: 1,
            place: String::new(),
            encoding: String::new(),
            line_ending: "LF",
            language: "Text",
            is_overwrite: false,
        },
        scroll,
    };
    Frame { windows: vec![window], bottom: Bottom::Echo(String::new()) }
}

fn text(line: usize, byte: usize) -> Option<Hit> {
    Some(Hit::Text { window: WindowId(7), line, byte })
}

#[test]
fn points_map_to_text() {
    let f = frame(None);
    assert_eq!(G.hit(&f, 6., 2., &CELLS), text(3, 1));
    assert_eq!(G.hit(&f, 6., 6., &CELLS), text(4, 0), "半分隠れた段の分だけ、次の段が上にある");
    assert_eq!(G.hit(&f, 7., 6., &CELLS), text(4, 3));
    assert_eq!(G.hit(&f, 50., 90., &CELLS), text(4, 9), "本文より下は最後の段");
    assert_eq!(G.hit(&f, 50., 105., &CELLS), None, "モードライン");
}

#[test]
fn the_caret_is_where_the_text_is() {
    let f = frame(None);
    assert_eq!(G.caret_row(&f, &CELLS), Some(("あいう", 3, 5., 5.)));
    let bottom = Bottom::Prompt {
        label: "Find: ".into(),
        input: Row { text: "x".into(), ..Row::default() },
        cursor: 1,
        notice: None,
        popup: Default::default(),
    };
    assert_eq!(G.caret_row(&Frame { bottom, ..f }, &CELLS), Some(("x", 1, 6., 110.)));
}

#[test]
fn dragging_the_thumb_keeps_it_under_the_pointer() {
    // 全体に比べて小さくても、つまみはつかめる大きさがある
    for size in [1e-9, 0.3, 0.9] {
        for progress in [0., 0.4, 1.] {
            let f = frame(Some((size, progress)));
            let w = &f.windows[0];
            let thumb = G.thumb(w).expect("thumb");
            assert!(thumb.y >= 0. && thumb.y + thumb.height <= 100.001 && thumb.height >= 24.);
            let y = thumb.y + 7.;
            assert_eq!(G.hit(&f, 95., y, &CELLS), Some(Hit::Thumb { window: w.id, grab: y - thumb.y }));
            assert!((G.progress(w, y, 7.) - progress).abs() < 1e-5);
        }
    }
}
