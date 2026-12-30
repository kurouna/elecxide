//! 元: elecxzy `utils/{editorGeometry,scrollbar}.test.ts`

use constants::ui::CURSOR_WIDTH;
use editor::{
    Axis, Border, BorderId, Bottom, BufferId, Cells, Cursor, CursorShape, Edge, Frame, ModeLine, Rect, Row,
    TabBar, TextMeasure, WindowFrame, WindowId,
};
use settings::Settings;
use testkit::Harness;
use ui_gpui::layout::geometry::{CaretRow, Geometry, Hit};

const G: Geometry = Geometry { width: 100., height: 120., line_height: 10., tab_scroll: 0. };
const CELLS: Cells = Cells { tab_width: 4 };

fn frame(scroll: Option<(f64, f64)>) -> Frame {
    let row = |line, text: &str| Row { line, text: text.into(), ..Row::default() };
    let window = WindowFrame {
        line_count: 1,
        id: WindowId(7),
        buffer: BufferId(1),
        is_active: true,
        is_panel: false,
        rect: Rect { x: 0., y: 0., width: 100., height: 110. },
        body: Rect { x: 0., y: 0., width: 100., height: 100. },
        fonts: Vec::new(),
        edge: 0.,
        right: 12.,
        gutter: 5.,
        signs: 0.,
        rows: vec![row(3, "abc"), row(4, "あいう")],
        hidden: 0.5,
        cursor: Some(Cursor { row: 1, byte: 3, shape: CursorShape::Bar }),
        labels: Vec::new(),
        mode_line: ModeLine { language: "Text", line_ending: "LF", ..ModeLine::default() },
        scroll,
    };
    Frame {
        tabs: None,
        windows: vec![window],
        borders: Vec::new(),
        bottom: Bottom::Echo(String::new()),
        bottom_rect: Rect { x: 0., y: 106., width: 100., height: 14. },
        margin: 2.,
    }
}

#[test]
fn points_map_to_panes() {
    let f = frame(None);
    assert_eq!(G.hit(&f, &CELLS, 6., 2.), Some(Hit::Text(WindowId(7))));
    assert_eq!(G.hit(&f, &CELLS, 50., 90.), Some(Hit::Text(WindowId(7))), "本文より下");
    assert_eq!(G.hit(&f, &CELLS, 50., 105.), None, "モードラインの何も無い所");
}

#[test]
fn the_caret_is_where_the_text_is() {
    let f = frame(None);
    assert_eq!(
        G.caret_row(&f, &CELLS),
        Some(CaretRow { text: "あいう", byte: 3, x: 5., y: 5., fonts: &[], shape: CursorShape::Bar })
    );
    let bottom = Bottom::Prompt {
        label: "Find: ".into(),
        input: Row { text: "x".into(), ..Row::default() },
        cursor: 1,
        shape: CursorShape::Bar,
        notice: None,
        popup: Default::default(),
    };
    assert_eq!(
        G.caret_row(&Frame { bottom, ..f }, &CELLS),
        Some(CaretRow { text: "x", byte: 1, x: 8., y: 108., fonts: &[], shape: CursorShape::Bar })
    );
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
            assert_eq!(G.hit(&f, &CELLS, 95., y), Some(Hit::Thumb { window: w.id, grab: y - thumb.y }));
            assert!((G.progress(w, y, 7.) - progress).abs() < 1e-5);
        }
    }
}

#[test]
fn parts_of_the_mode_line_can_be_pressed() {
    let f = frame(None);
    let w = &f.windows[0];
    let placed = G.mode_line(w, f.margin, &CELLS);
    let (language, at, _) = placed.iter().find(|(s, ..)| s.text == "Text").expect("language");
    let action = language.action.clone().expect("action");
    assert_eq!(G.hit(&f, &CELLS, at.x + 1., 105.), Some(Hit::Press { window: w.id, action }));
    let last = placed.last().expect("last").1;
    assert!((last.x + last.width - (100. - f.margin)).abs() < 1e-3, "右の端にそろう");
    let mut narrow = w.clone();
    narrow.rect.width = 20.;
    assert!(G.mode_line(&narrow, 2., &CELLS).iter().all(|(s, ..)| s.text != "Text"));
}

#[test]
fn a_border_is_easy_to_grab() {
    let mut f = frame(Some((0.5, 0.)));
    let rect = Rect { x: 98., y: 0., width: 0., height: 110. };
    f.borders = vec![Border { id: BorderId::Dock(Edge::Left), axis: Axis::Row, rect }];
    for x in [95., 98., 101.] {
        assert_eq!(G.hit(&f, &CELLS, x, 50.), Some(Hit::Border(f.borders[0].clone())), "つまみより手前");
    }
    assert!(!matches!(G.hit(&f, &CELLS, 90., 50.), Some(Hit::Border(_))));
}

fn bar(h: &mut Harness, shown: usize) -> TabBar {
    let names = ["a", "b", "c", "d", "e"].map(|n| n.repeat(60));
    for name in &names {
        h.open(name, "|");
    }
    let mut bar = h.frame().tabs.expect("tabs");
    bar.rect = Rect { x: 10., y: 0., width: 200., height: 14. };
    bar.tabs.iter_mut().enumerate().for_each(|(i, t)| t.is_shown = i == shown);
    bar
}

#[test]
fn the_shown_tab_is_scrolled_into_view() {
    let settings = Settings { show_file_tabs: true, ..Settings::default() };
    let mut h = Harness::with_settings(settings);
    for shown in 0..6 {
        let bar = bar(&mut h, shown);
        for start in [0., 70., 1e6] {
            let g = Geometry { tab_scroll: start, ..G };
            let scroll = g.tab_scroll(&bar, &CELLS, true);
            let place = Geometry { tab_scroll: scroll, ..G }.tabs(&bar, &CELLS)[shown].all;
            assert!(place.x >= 10. - 1e-3 && place.x + place.width <= 210. + 1e-3, "{shown} {place:?}");
        }
    }
    let bar = bar(&mut h, 0);
    let g = Geometry { tab_scroll: 100., ..G };
    assert_eq!(g.tab_scroll(&bar, &CELLS, false), 100., "ホイールで送った位置は保つ");
}

#[test]
fn tabs_are_hit_and_dropped() {
    let settings = Settings { show_file_tabs: true, ..Settings::default() };
    let mut h = Harness::with_settings(settings);
    let bar = bar(&mut h, 0);
    let places = G.tabs(&bar, &CELLS);
    let f = Frame { tabs: Some(bar.clone()), ..frame(None) };
    let (second, id) = (places[1], bar.tabs[1].buffer);
    assert_eq!(G.hit(&f, &CELLS, second.title.x, 5.), Some(Hit::Tab(id)));
    assert_eq!(G.hit(&f, &CELLS, second.close.x + 1., 5.), Some(Hit::CloseTab(id)));
    let middle = |n: usize| places[n].all.x + places[n].all.width / 2.;
    let drop = |x| G.tab_drop(&bar, &CELLS, id, x);
    assert_eq!(
        [drop(0.), drop(middle(1)), drop(middle(2) - 1.), drop(middle(2) + 1.), drop(1e6)],
        [0, 1, 1, 2, 5]
    );
}

#[test]
fn the_caret_stays_inside_its_pane() {
    let mut f = frame(None);
    let caret = G.caret(&f, &CELLS).expect("caret");
    assert_eq!(caret.rect, Rect { x: 7., y: 5., width: CURSOR_WIDTH, height: 10. });
    assert_eq!((caret.clip, caret.pane), (f.windows[0].body, f.windows[0].body));
    // 横に送ったら、行番号の上には出さない
    f.windows[0].rows[1].scroll_x = 4.;
    assert_eq!(G.caret(&f, &CELLS).expect("caret").clip.x, 7., "切れた字は見せず、印を置く");
    // 上書きなら文字の幅、行の終わりでは数字の幅
    f.windows[0].cursor = Some(Cursor { row: 1, byte: 3, shape: CursorShape::Block });
    assert_eq!(G.caret(&f, &CELLS).expect("caret").rect.width, 2.);
    f.windows[0].cursor = Some(Cursor { row: 0, byte: 3, shape: CursorShape::Block });
    assert_eq!(G.caret(&f, &CELLS).expect("caret").rect.width, 1.);
    f.windows[0].cursor = None;
    assert_eq!(G.caret(&f, &CELLS), None);
}

/// サイドバーの題は、中身の上にある。
#[test]
fn a_title_above_moves_everything_below_it() {
    let mut f = frame(None);
    f.windows[0].body.y = 10.;
    let w = &f.windows[0];
    assert_eq!((G.mode_line_rect(w).y, G.row_y(w, 1)), (0., 15.));
    assert_eq!(G.hit(&f, &CELLS, 50., 105.), Some(Hit::Text(w.id)));
    let (_, at, _) =
        G.mode_line(w, 2., &CELLS).into_iter().find(|(s, ..)| s.action.is_some()).expect("segment");
    assert!(matches!(G.hit(&f, &CELLS, at.x + 0.5, 5.), Some(Hit::Press { .. })));
}

/// 折り返さない段は、右の余白の手前で、文字の途中でない所で切り、続きがある印を置く。
#[test]
fn a_long_row_is_cut_between_letters() {
    let mut f = frame(None);
    let w = &mut f.windows[0];
    let clip = |w: &WindowFrame| G.row_clip(w, &w.rows[0], 2., &CELLS);
    w.rows[0].text = "a".repeat(83);
    assert_eq!(clip(w), (w.body, [false, false]), "余白の手前にちょうど収まる");
    w.rows[0].text = "あ".repeat(50);
    let (rect, cuts) = clip(w);
    assert_eq!((rect.x + rect.width, cuts), (85., [false, true]));
    w.rows[0].scroll_x = 3.;
    let (rect, cuts) = clip(w);
    assert_eq!((rect.x, rect.x + rect.width, cuts), (8., 86., [true, true]));
    w.mode_line.wrap = Some("Wrap");
    assert_eq!(clip(w).1, [true, false], "折り返した段の終わりの空白");
}

#[test]
fn text_starts_below_the_upper_margin() {
    let mut f = frame(None);
    f.windows[0].edge = 6.;
    assert_eq!(G.row_y(&f.windows[0], 1), 11.);
    assert_eq!(G.hit(&f, &CELLS, 50., 2.), Some(Hit::Text(WindowId(7))));
}

/// 上書きの四角は、いくつかの符号でできた 1 文字の全体にかぶさる。
#[test]
fn a_block_covers_a_whole_letter() {
    for letter in ["あ", "👨‍👩‍👧‍👦", "e\u{301}"] {
        let text = format!("{letter}x");
        let row = CaretRow { text: &text, byte: 0, x: 0., y: 0., fonts: &[], shape: CursorShape::Block };
        assert_eq!(G.cursor(&row, &CELLS).width, CELLS.span(&text, 0..letter.len()).1, "{letter}");
    }
}

/// 幅の無い文字の上でも、カーソルは見える。
#[test]
fn a_cursor_on_a_letter_without_width_is_seen() {
    for shape in [CursorShape::Block, CursorShape::Underline] {
        let row = CaretRow { text: "\u{200b}x", byte: 0, x: 0., y: 0., fonts: &[], shape };
        assert_eq!(CELLS.span(row.text, 0..3), (0., 0.));
        assert_eq!(G.cursor(&row, &CELLS).width, CURSOR_WIDTH);
    }
}

/// どんなに狭くても、右のものが左のものに重ならない。
#[test]
fn the_parts_of_a_narrow_mode_line_do_not_overlap() {
    let mut f = frame(None);
    let w = &mut f.windows[0];
    w.mode_line = ModeLine { pinned: Some(false), name: "*Workspace*".into(), ..ModeLine::default() };
    for width in [3., 8., 12., 16., 20., 100.] {
        w.rect.width = width;
        let placed = G.mode_line(w, 2., &CELLS);
        assert!(placed.is_sorted_by(|(_, a, _), (_, b, joint)| a.x + a.width <= b.x - joint), "{width}");
    }
}

/// つまみは、余白が狭くても描ける幅を残す。
#[test]
fn the_thumb_is_drawn_in_a_narrow_margin() {
    let mut f = frame(Some((0.5, 0.)));
    for right in [12., 6., 2., 0.] {
        f.windows[0].right = right;
        let thumb = G.thumb(&f.windows[0]).expect("thumb");
        let drawn = G.drawn_thumb(&f.windows[0]).expect("thumb");
        assert!(drawn.x >= thumb.x && drawn.x + drawn.width <= thumb.x + thumb.width);
        assert!(drawn.width >= right / 2., "{right}: {}", drawn.width);
    }
}

/// 前のものとの間の文字は、先頭に来たものには付かない。
#[test]
fn joints_are_dropped_with_the_parts_before_them() {
    let mut f = frame(None);
    let w = &mut f.windows[0];
    let shown = |w: &WindowFrame| -> Vec<String> {
        let placed = G.mode_line(w, 2., &CELLS).into_iter();
        placed
            .map(|(s, _, joint)| if joint > 0. { format!("{}{}", s.joint, s.text) } else { s.text })
            .collect()
    };
    w.mode_line.encoding = "utf-8".into();
    assert_eq!(shown(w), ["--", " ", "UTF-8", ":LF", " | Text", " | L:0 C:??"]);
    w.rect.width = 30.;
    assert_eq!(shown(w), ["--", " ", "Text", " | L:0 C:??"]);
    // パスを省いても、名前は状態から離れている
    (w.mode_line.name, w.mode_line.dir) = ("a.rs".into(), "~/some/where/".into());
    assert_eq!(shown(w)[..2], ["--", " a.rs"]);
    w.rect.width = 80.;
    assert_eq!(shown(w)[..3], ["--", " ~/some/where/", "a.rs"]);
}
