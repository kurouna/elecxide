//! 元: elecxzy `utils/{editorGeometry,scrollbar}.test.ts`

use constants::ui::{CURSOR_WIDTH, FIELD_LINE_HEIGHT, MODE_LINE_MARGIN};
use editor::{
    Action, Arrangement, Axis, Border, BorderId, Bottom, BufferId, Cell, Cells, CodeFrame, Cursor,
    CursorShape, Edge, Frame, Icon, ModeLine, Picture, PictureFormat, PictureFrame, PictureSource, Popup,
    Rect, Row, Stroke, StrokeKind, TabBar, TextMeasure, Typeface, WindowFrame, WindowId, fit,
};
use proptest::prelude::*;
use settings::Settings;
use style::Face;
use testkit::{Harness, WIDE_FONT, WideBands};
use ui_gpui::layout::geometry::{CaretRow, Geometry, Hit, Piece, Pointer};

const G: Geometry = Geometry { width: 100., height: 120., tab_scroll: 0. };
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
        is_list: false,
        line_height: 10.,
        edge: 0.,
        right: 12.,
        gutter: 5.,
        signs: 0.,
        rows: vec![row(3, "abc"), row(4, "あいう")],
        codes: Vec::new(),
        pictures: Vec::new(),
        hidden: 0.5,
        is_wrapped: false,
        cursor: Some(Cursor { row: 1, byte: 3, shape: CursorShape::Bar }),
        labels: Vec::new(),
        mode_line: ModeLine { language: "Text", line_ending: "LF", ..ModeLine::default() },
        scroll,
    };
    Frame {
        notice: None,
        tabs: None,
        windows: vec![window],
        borders: Vec::new(),
        bottom: Bottom::Echo(String::new()),
        bottom_rect: Rect { x: 0., y: 106., width: 100., height: 14. },
        margin: 2.,
        bottom_margin: 3.,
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
        Some(CaretRow {
            text: "あいう",
            arrangement: &Arrangement::default(),
            byte: 3,
            x: 5.,
            limit: None,
            y: 5.,
            height: 10.,
            typeface: Typeface::Text(&[]),
            shape: CursorShape::Bar
        })
    );
    let bottom = Bottom::Prompt {
        label: "Find: ".into(),
        input: Box::new(Row { text: "x".into(), ..Row::default() }),
        cursor: 1,
        shape: CursorShape::Bar,
        notice: None,
        popup: Default::default(),
        count: String::new(),
    };
    assert_eq!(
        G.caret_row(&Frame { bottom, ..f }, &CELLS),
        Some(CaretRow {
            text: "x",
            arrangement: &Arrangement::default(),
            byte: 1,
            x: 9.,
            limit: None,
            y: 102.,
            height: FIELD_LINE_HEIGHT,
            typeface: Typeface::Field,
            shape: CursorShape::Bar
        })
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
    let mut f = frame(None);
    f.windows[0].rect.width = 120.;
    let w = &f.windows[0];
    let placed = G.mode_line(w, &CELLS);
    let (language, at, _) = placed.iter().find(|(s, ..)| s.text == "Text").expect("language");
    let action = language.action.clone().expect("action");
    assert_eq!(G.hit(&f, &CELLS, at.x + 1., 105.), Some(Hit::Press { window: w.id, action }));
    let last = placed.last().expect("last").1;
    assert!((last.x + last.width - (120. - MODE_LINE_MARGIN)).abs() < 1e-3, "右の端にそろう");
    let mut narrow = w.clone();
    narrow.rect.width = 40.;
    assert!(G.mode_line(&narrow, &CELLS).iter().all(|(s, ..)| s.text != "Text"));
}

/// 帯の中は、帯の書体で測る。描いた所と押せる所がずれない。
#[test]
fn bars_are_measured_in_their_own_font() {
    let measure = WideBands(CELLS);
    let mut f = frame(None);
    f.windows[0].rect.width = 400.;
    let w = &f.windows[0];
    let last = |measure: &dyn TextMeasure| G.mode_line(w, measure).last().expect("last").1;
    assert_eq!(last(&measure).width, last(&CELLS).width * 2.);
    let (segment, at, _) =
        G.mode_line(w, &measure).into_iter().find(|(s, ..)| s.text == "Text").expect("language");
    let pressed = Some(Hit::Press { window: w.id, action: segment.action.expect("action") });
    assert_eq!(G.hit(&f, &measure, at.x + at.width - 0.5, 105.), pressed);
}

/// ミニバッファの中も、その書体で測る。段の高さも、本文に引かれない。
#[test]
fn the_minibuffer_is_measured_in_its_own_font() {
    let bottom = Bottom::Prompt {
        label: "Find: ".into(),
        input: Box::new(Row { text: "xyz".into(), ..Row::default() }),
        cursor: 2,
        shape: CursorShape::Block,
        notice: None,
        popup: Default::default(),
        count: String::new(),
    };
    let mut f =
        Frame { bottom, bottom_rect: Rect { x: 0., y: 200., width: 100., height: 28. }, ..frame(None) };
    let measure = WideBands(CELLS);
    f.windows[0].line_height = 60.;
    let caret = G.caret(&f, &measure).expect("caret");
    // 余白の 3、倍の幅の問いが 12、手前の 2 文字が 4
    assert_eq!(caret.rect, Rect { x: 19., y: 204., width: 2., height: FIELD_LINE_HEIGHT });
    let row = G.caret_row(&f, &measure).expect("row");
    let popup = Popup { items: vec!["a".into()], ..Popup::default() };
    let wide = Geometry { width: 300., ..G };
    let (place, _) = wide.popup(&row, &popup, 10., &measure);
    assert_eq!((place.rect.x, place.rect.y), (19., 194.), "下に入らなければ、上に出す");
}

/// 狭い所の文字は、書記素の途中では切らず、続きがあると分かるようにする。印は 2 桁。
#[test]
fn what_does_not_fit_is_cut_with_a_mark() {
    assert_eq!(fit("off", 3., &CELLS), "off");
    assert_eq!(fit("abcdef", 5., &CELLS), "abc…");
    assert_eq!(fit("あいう", 5., &CELLS), "あ…");
    assert_eq!(fit("ab cdef", 5., &CELLS), "ab…", "印の前に空白を残さない");
    assert_eq!(fit("👨‍👩‍👧👨‍👩‍👧", 3., &CELLS), "…", "つながった絵文字をばらさない");
    assert_eq!(fit("abc", -1., &CELLS), "…");
}

proptest! {
    #[test]
    fn what_is_cut_fits(s in "[a-c あい👨\u{200d}👧\u{301}]{0,12}", room in 2f32..20.) {
        let shown = fit(&s, room, &CELLS);
        prop_assert!(CELLS.width(&shown) <= room, "{shown:?}");
        let kept = shown.strip_suffix('…').unwrap_or(&shown);
        prop_assert!(s.starts_with(kept));
        prop_assert_eq!(*shown == *s, CELLS.width(&s) <= room);
    }
}

/// 右の端に寄せる文字は、段の半分に収める。
#[test]
fn a_long_tail_stays_in_its_half() {
    let mut f = frame(None);
    let mut tail_of = |text: &str| {
        let w = &mut f.windows[0];
        w.rows[0].tail = Some((text.into(), Face::Comment));
        let (x, shown) = G.tail(w, &w.rows[0], &CELLS).expect("tail");
        (x, shown.into_owned())
    };
    // 右の余白が 12 なので 88 まで。半分の 50 から始めて、38 桁入る
    assert_eq!(tail_of("off"), (85., "off".into()));
    assert_eq!(tail_of(&"a".repeat(38)), (50., "a".repeat(38)));
    assert_eq!(tail_of(&"a".repeat(39)), (50., format!("{}…", "a".repeat(36))));
}

/// サイドバーの一覧は、その書体と行の高さで場所を決める。隣の本文には引かれない。
#[test]
fn a_list_is_placed_by_its_own_font_and_line() {
    let measure = WideBands(CELLS);
    let mut f = frame(None);
    let w = &mut f.windows[0];
    (w.is_list, w.line_height, w.hidden) = (true, 20., 0.);
    w.rows[1].spots = vec![(3..6, Action::Follow(7))];
    // 左の余白が 5、全角 1 つが倍の 4
    assert_eq!(G.caret(&f, &measure).expect("caret").rect, Rect { x: 9., y: 20., width: 2., height: 20. });
    let press = Some(Hit::Press { window: WindowId(7), action: Action::Follow(7) });
    let hits = [(8.5, 30.), (9., 30.), (12.5, 39.), (13.5, 30.), (9., 19.)];
    assert_eq!(hits.map(|(x, y)| G.hit(&f, &measure, x, y) == press), [false, true, true, false, false]);
}

/// モードラインとミニバッファの余白は、本文の余白に引かれない。
#[test]
fn margins_of_the_bands_do_not_follow_the_text() {
    let bottom = Bottom::Prompt {
        label: String::new(),
        input: Box::default(),
        cursor: 0,
        shape: CursorShape::Bar,
        notice: None,
        popup: Default::default(),
        count: String::new(),
    };
    let mut f = Frame { bottom, ..frame(None) };
    f.windows[0].rect.width = 400.;
    for margin in [2., 13., 40.] {
        f.margin = margin;
        let first = G.mode_line(&f.windows[0], &CELLS).first().expect("first").1.x;
        assert_eq!((first, G.caret(&f, &CELLS).expect("caret").rect.x), (MODE_LINE_MARGIN, 3.));
    }
}

/// 太字は、ふつうの字より広い。その幅で場所を取らないと、次のものと重なる。
#[test]
fn a_strong_name_has_room() {
    struct Bold;
    impl TextMeasure for Bold {
        fn x_at(&self, line: &str, byte: usize) -> f32 {
            CELLS.x_at(line, byte)
        }
        fn width(&self, line: &str) -> f32 {
            CELLS.width(line)
        }
        fn strong_width(&self, line: &str) -> f32 {
            CELLS.width(line) * 1.5
        }
        fn span(&self, line: &str, range: std::ops::Range<usize>) -> (f32, f32) {
            CELLS.span(line, range)
        }
        fn byte_at(&self, line: &str, x: f32) -> usize {
            CELLS.byte_at(line, x)
        }
    }
    let mut w = frame(None).windows[0].clone();
    (w.rect.width, w.mode_line.name) = (400., "main.rs".into());
    let placed = G.mode_line(&w, &Bold);
    let at = placed.iter().position(|(s, ..)| s.text == "main.rs").expect("name");
    assert_eq!(placed[at].1.width, 10.5);
}

/// ピンは絵で描く。名前の長さによらず、いつも同じ幅で、押せる。
#[test]
fn a_pin_is_as_wide_as_a_picture() {
    let f = frame(None);
    let mut w = f.windows[0].clone();
    w.mode_line = ModeLine { is_panel: true, name: "Git".into(), ..Default::default() };
    let pin = |pinned: bool, w: &mut WindowFrame| {
        w.mode_line.pinned = Some(pinned);
        let placed = G.mode_line(w, &CELLS);
        let (segment, at, _) = placed.into_iter().find(|(s, ..)| s.icon.is_some()).expect("a pin");
        (segment.icon, segment.action.is_some(), at.width)
    };
    let (off, on) = (pin(false, &mut w), pin(true, &mut w));
    assert_eq!((off.0, on.0), (Some(Icon::Pin), Some(Icon::Pinned)));
    assert!(off.1 && on.1 && off.2 == on.2 && off.2 > 0., "{off:?} {on:?}");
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
            let g = Geometry { tab_scroll: scroll, ..G };
            let marks = g.more_tabs(&bar, &g.tabs(&bar, &CELLS));
            assert_eq!(marks.map(|m| m.is_some()), [shown > 0, shown < 5], "{shown}: 隠れている側にだけ出る");
            let left = marks[0].map_or(10., |m| m.x + m.width);
            let right = marks[1].map_or(210., |m| m.x);
            assert!(place.x >= left - 1e-3 && place.x + place.width <= right + 1e-3, "印の下に隠れない");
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
    // 右の端の印を押せば、帯の半分だけ送る。下に隠れたタブは押せない
    assert_eq!(G.hit(&f, &CELLS, 209., 5.), Some(Hit::MoreTabs(100.)));
    let scrolled = Geometry { tab_scroll: 100., ..G };
    assert_eq!(scrolled.hit(&f, &CELLS, 11., 5.), Some(Hit::MoreTabs(-100.)));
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

/// 元: elecxzy `utils/wrap/wrapCoords.test.ts` 「ぶら下げた空白の上の座標」
#[test]
fn the_caret_stays_in_sight_on_hanging_blanks() {
    let mut f = frame(None);
    let w = &mut f.windows[0];
    (w.is_wrapped, w.rows) = (true, vec![Row { text: "a".to_owned() + &" ".repeat(200), ..Row::default() }]);
    for shape in [CursorShape::Bar, CursorShape::Block] {
        for byte in [0, 50, 90, 201] {
            f.windows[0].cursor = Some(Cursor { row: 0, byte, shape });
            let rect = G.caret(&f, &CELLS).expect("caret").rect;
            assert!(rect.x >= 5. && rect.x + rect.width <= 88., "{shape:?} {byte}: {rect:?}");
            assert_eq!(rect.x == 5. + byte as f32, byte < 80, "{byte}");
            assert_eq!(G.hit(&f, &CELLS, rect.x + 0.5, rect.y + 9.), Some(Hit::Text(WindowId(7))), "{byte}");
        }
    }
    // 本文の幅が無くても、行番号の上には出ない
    f.windows[0].body.width = 10.;
    assert_eq!(G.caret(&f, &CELLS).expect("caret").rect.x, 5.);
}

/// サイドバーの題は、中身の上にある。
#[test]
fn a_title_above_moves_everything_below_it() {
    let mut f = frame(None);
    f.windows[0].body.y = 10.;
    let w = &f.windows[0];
    assert_eq!((G.mode_line_rect(w).y, G.row_y(w, 1)), (0., 15.));
    assert_eq!(G.hit(&f, &CELLS, 50., 105.), Some(Hit::Text(w.id)));
    let (_, at, _) = G.mode_line(w, &CELLS).into_iter().find(|(s, ..)| s.action.is_some()).expect("segment");
    assert!(matches!(G.hit(&f, &CELLS, at.x + 0.5, 5.), Some(Hit::Press { .. })));
}

#[test]
fn pressing_a_cut_mark_shows_the_whole_line() {
    let mut f = frame(None);
    let press = |line| Some(Hit::Press { window: WindowId(7), action: Action::Expand(line) });
    assert_eq!(G.hit(&f, &CELLS, 86., 2.), Some(Hit::Text(WindowId(7))), "切れていなければ、印は無い");
    let w = &mut f.windows[0];
    w.rows[0].text = "あ".repeat(50);
    w.rows[1].text = "a".repeat(200);
    w.rows[1].scroll_x = 20.;
    assert_eq!(G.hit(&f, &CELLS, 85.5, 2.), press(3));
    assert_eq!(G.hit(&f, &CELLS, 84., 2.), Some(Hit::Text(WindowId(7))), "印の手前は本文");
    assert_eq!([G.hit(&f, &CELLS, 6.5, 7.), G.hit(&f, &CELLS, 86.5, 7.)], [press(4), press(4)]);
}

/// 押せる所では手の形にし、本文と境目では、その形にする。
#[test]
fn the_pointer_tells_what_can_be_pressed() {
    let press = Hit::Press { window: WindowId(7), action: Action::Expand(0) };
    for hit in [press, Hit::Tab(BufferId(1)), Hit::CloseTab(BufferId(1))] {
        assert!(hit.is_pressable(), "{hit:?}");
    }
    for hit in [Hit::Text(WindowId(7)), Hit::Thumb { window: WindowId(7), grab: 0. }] {
        assert!(!hit.is_pressable(), "{hit:?}");
    }
    let mut f = frame(None);
    let rect = Rect { x: 98., y: 0., width: 1., height: 100. };
    let border = |axis| Border { id: BorderId::Dock(Edge::Left), axis, rect };
    f.borders = vec![border(Axis::Row), border(Axis::Column)];
    let shapes = |f: &Frame, on| G.pointers(f, &CELLS, on).into_iter().map(|(_, p)| p).collect::<Vec<_>>();
    assert_eq!(shapes(&f, false), [Pointer::Text, Pointer::Row, Pointer::Column]);
    assert_eq!(shapes(&f, true).last(), Some(&Pointer::Button), "いちばん手前");
    f.windows[0].is_panel = true;
    assert_eq!(shapes(&f, false)[0], Pointer::Text, "サイドバーでも、エージェントへの依頼は打てる");
    f.windows[0].is_list = true;
    assert_eq!(shapes(&f, false), [Pointer::Row, Pointer::Column], "一覧には打てない");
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
    // タブは、文字の数は少なくても幅がある
    w.rows[0].text = "\tab".into();
    assert_eq!(G.row_clip(w, &w.rows[0], 2., &Cells { tab_width: 200 }).1, [false, true]);
    w.rows[0].text = "あ".repeat(50);
    w.rows[0].scroll_x = 3.;
    let (rect, cuts) = clip(w);
    assert_eq!((rect.x, rect.x + rect.width, cuts), (8., 86., [true, true]));
    w.is_wrapped = true;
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
        let row = CaretRow {
            text: &text,
            arrangement: &Arrangement::default(),
            byte: 0,
            x: 0.,
            limit: None,
            y: 0.,
            height: 10.,
            typeface: Typeface::Text(&[]),
            shape: CursorShape::Block,
        };
        assert_eq!(G.cursor(&row, &CELLS).width, CELLS.span(&text, 0..letter.len()).1, "{letter}");
    }
}

/// 幅の無い文字の上でも、カーソルは見える。
#[test]
fn a_cursor_on_a_letter_without_width_is_seen() {
    for shape in [CursorShape::Block, CursorShape::Underline] {
        let row = CaretRow {
            text: "\u{200b}x",
            arrangement: &Arrangement::default(),
            byte: 0,
            x: 0.,
            limit: None,
            y: 0.,
            height: 10.,
            typeface: Typeface::Text(&[]),
            shape,
        };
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
        let placed = G.mode_line(w, &CELLS);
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
        let placed = G.mode_line(w, &CELLS).into_iter();
        placed
            .map(|(s, _, joint)| if joint > 0. { format!("{}{}", s.joint, s.text) } else { s.text })
            .collect()
    };
    w.rect.width = 120.;
    w.mode_line.encoding = "utf-8".into();
    assert_eq!(shown(w), ["--", " ", "UTF-8", ":LF", " | Text", " | L:0 C:??"]);
    w.rect.width = 50.;
    assert_eq!(shown(w), ["--", " ", "Text", " | L:0 C:??"]);
    // パスを省いても、名前は状態から離れている
    (w.mode_line.name, w.mode_line.dir) = ("a.rs".into(), "~/some/where/".into());
    assert_eq!(shown(w)[..2], ["--", " a.rs"]);
    w.rect.width = 100.;
    assert_eq!(shown(w)[..3], ["--", " ~/some/where/", "a.rs"]);
}

/// 離して置いた文字の上でだけ押せる。大きい文字では、その分だけ広い。
#[test]
fn links_are_pressed_on_their_letters() {
    let mut f = frame(None);
    let cells = vec![Cell { start: 0, x: 0. }, Cell { start: 2, x: 20. }];
    f.windows[0].rows[0] = Row {
        text: "a\tlink".into(),
        arrangement: Arrangement { size: 2., cells },
        spots: vec![(2..4, Action::Follow(7))],
        ..Row::default()
    };
    let hit = |x: f32, y: f32| G.hit(&f, &CELLS, x, y);
    let press = || Some(Hit::Press { window: WindowId(7), action: Action::Follow(7) });
    let text = || Some(Hit::Text(WindowId(7)));
    // 左の余白が 5、欄の左端が 20、2 文字で 4
    let hits = [24.9, 25., 28.9, 29.].map(|x| hit(x, 2.));
    assert_eq!(hits, [text(), press(), press(), text()]);
    assert_eq!([hit(26., 6.), hit(26., 60.)], [text(), text()], "ほかの段と、段の無い所");
}

#[test]
fn the_copy_button_is_at_the_top_right_of_the_code() {
    let mut f = frame(None);
    let code = CodeFrame { rows: 0..2, action: Action::CopyCode(3), is_copied: false };
    f.windows[0].codes = vec![code.clone()];
    let ground = |width| Stroke { kind: StrokeKind::Fill, x: 0., width, face: style::Face::CodeBlock };
    f.windows[0].rows[0].strokes = vec![ground(60.)];
    let w = &f.windows[0];
    let button = G.copy_button(w, &code, &CELLS);
    // 1 段目は半分隠れている
    assert_eq!((button.y, button.x + button.width), (0., 65.));
    let codes = [(50., 2.), (50., 14.9), (50., 15.1), (200., 2.)].map(|(x, y)| G.code_at(w, x, y));
    assert_eq!(codes, [Some(0), Some(0), None, None]);
    let press = Some(Hit::Press { window: WindowId(7), action: Action::CopyCode(3) });
    assert_eq!(G.hit(&f, &CELLS, 60., 5.), press);
    f.windows[0].rows[0].strokes = vec![ground(500.)];
    let button = G.copy_button(&f.windows[0], &code, &CELLS);
    assert_eq!(button.x + button.width, 88., "スクロールバーに重ねない");
}

/// 横に送って見えなくなった文字は、押せない。
#[test]
fn hidden_links_are_not_pressed() {
    let mut f = frame(None);
    let row = &mut f.windows[0].rows[0];
    (row.text, row.scroll_x) = ("links and more".into(), 4.);
    row.spots = vec![(0..14, Action::Follow(7))];
    let press = Some(Hit::Press { window: WindowId(7), action: Action::Follow(7) });
    // 左の余白が 5 で、段は 1 から始まる
    let hits = [2., 4.9, 5.5, 10.].map(|x| G.hit(&f, &CELLS, x, 2.) == press);
    assert_eq!(hits, [false, false, false, true], "行番号の欄と、切れている印の上");
}

fn code(rows: std::ops::Range<usize>) -> CodeFrame {
    CodeFrame { rows, action: Action::CopyCode(3), is_copied: false }
}

proptest! {
    /// ボタンの上にいる間は、いつもそのかたまりを指している。押せるのに見えないボタンは無い。
    #[test]
    fn the_copy_button_stays_on_its_code(
        (width, hidden) in (8f32..60., 0f32..1.),
        (start, len) in (0usize..3, 1usize..4),
        ground in 0f32..80.,
        (x, y) in (0f32..60., 0f32..100.),
    ) {
        let mut f = frame(None);
        let w = &mut f.windows[0];
        (w.rect.width, w.body.width, w.right, w.hidden) = (width, width, 2., hidden);
        let strokes = vec![Stroke { kind: StrokeKind::Fill, x: 0., width: ground, face: style::Face::CodeBlock }];
        w.rows = vec![Row { strokes, ..Row::default() }; 6];
        w.codes = vec![code(start..start + len)];
        let w = &f.windows[0];
        let at = G.copy_button(w, &w.codes[0], &CELLS);
        prop_assert!(at.x >= 5. && at.x + at.width <= width - 2. + 1e-3, "{at:?}");
        prop_assert!(at.y + at.height <= G.row_y(w, start + len) + 1e-3, "{at:?}");
        if matches!(G.hit(&f, &CELLS, x, y), Some(Hit::Press { .. })) {
            prop_assert_eq!(G.code_at(w, x, y), Some(0));
        }
    }
}

/// `Frame` の番号が食い違っていても落ちない。
#[test]
fn a_button_without_its_row_is_survived() {
    let f = frame(None);
    let at = G.copy_button(&f.windows[0], &code(9..10), &CELLS);
    assert_eq!(at.width, 0.);
}

/// 本文だけの書体でも、描く所と押せる所が同じになる。
#[test]
fn places_are_measured_in_the_fonts_of_the_buffer() {
    let h = Harness::default();
    let mut f = frame(None);
    let w = &mut f.windows[0];
    w.rows[1].text = "あ".repeat(50);
    w.rows[0].strokes =
        vec![Stroke { kind: StrokeKind::Fill, x: 0., width: 70., face: style::Face::CodeBlock }];
    let button = |w: &WindowFrame| G.copy_button(w, &code(0..1), &h.host).width;
    let clip = |w: &WindowFrame| G.row_clip(w, &w.rows[1], 2., &h.host).0;
    let plain = (button(w), clip(w));
    w.fonts = vec![WIDE_FONT.into()];
    assert_eq!((button(w), plain.0), (20., 16.), "余白の 12 は変わらず、文字だけが倍になる");
    assert_eq!((clip(w).width, plain.1.width), (81., 85.), "4 の幅の文字の間で切る");
    let pressed: Vec<bool> = (160..176)
        .map(|x| matches!(G.hit(&f, &h.host, x as f32 / 2., 7.), Some(Hit::Press { .. })))
        .collect();
    let mark = clip(&f.windows[0]);
    let left = mark.x + mark.width;
    let expected: Vec<bool> = (160..176).map(|x| (left..left + 4.).contains(&(x as f32 / 2.))).collect();
    assert_eq!(pressed, expected, "印も、倍の幅で押せる");
}

/// 上に隠れている分だけ、上にはみ出す。
#[test]
fn a_picture_is_placed_from_its_first_row() {
    let mut f = frame(None);
    let w = &mut f.windows[0];
    (w.edge, w.rect.x) = (6., 20.);
    let format = PictureFormat::Svg { levels: 1 };
    let source = PictureSource::Bytes(std::sync::Arc::from(&b""[..]));
    let picture = std::sync::Arc::new(Picture { format, source, width: 60., height: 90. });
    let at =
        |row| G.picture(w, &PictureFrame { row, x: 3., width: 30., height: 45., picture: picture.clone() });
    assert_eq!(at(0), Rect { x: 28., y: 1., width: 30., height: 45. });
    assert_eq!((at(1).y, at(-3).y), (G.row_y(w, 1), -29.));
}

/// 絵は、本文に重ねるどれよりも奥に描く。
#[test]
fn pictures_are_behind_everything_laid_over_the_text() {
    assert!(Piece::ORDER.is_sorted_by(|a, b| a < b), "どれも 1 度だけ描く");
    assert_eq!(Piece::ORDER[..2], [Piece::Rows, Piece::Pictures]);
}

/// 右から左へ書く段では、行末のカーソルは左端にある。段の幅は、それによらない。
#[test]
fn a_row_from_right_to_left_is_cut_too() {
    let mut f = frame(None);
    let w = &mut f.windows[0];
    w.rows[0].text = "א".repeat(200);
    assert_eq!(G.row_clip(w, &w.rows[0], 2., &testkit::Leftward(CELLS)).1, [false, true]);
}

/// 入力欄は、問いが出ている間だけ押せる。
#[test]
fn the_field_is_pressed_while_asking() {
    let mut h = Harness::new("|test");
    let hit = |h: &Harness| {
        let f = h.frame();
        let line = f.bottom_rect;
        let shapes = G.pointers(&f, &CELLS, false);
        let is_text = |x: f32| {
            shapes.iter().any(|(r, s)| r.y == line.y && *s == Pointer::Text && r.x <= x && x < r.x + r.width)
        };
        (G.hit(&f, &CELLS, line.x + 9., line.y + line.height / 2.), [is_text(line.x), is_text(line.x + 9.)])
    };
    assert_eq!(hit(&h), (None, [false; 2]));
    h.keys("M-x");
    assert_eq!(hit(&h), (Some(Hit::Field), [false, true]));
    assert!(!Hit::Field.is_pressable());
}

/// 入力欄のカーソルは、終わりの 1 桁まで見え、問い、件数、知らせには重ならない。
#[test]
fn the_cursor_of_the_field_stays_in_it() {
    for (label, notice, count, clip) in [
        ("M-x ", None, "", (7., 100.)),
        ("M-x ", None, "1/2", (7., 94.)),
        ("M-x ", Some("[No match]"), "1/2", (7., 10.)),
        ("M-x ", Some("[No match]"), "", (7., 10.)),
    ] {
        let mut f = frame(None);
        let input = Box::new(Row { text: "ab".into(), ..Row::default() });
        let (notice, shape) = (notice.map(str::to_owned), CursorShape::Block);
        let (label, count, popup) = (label.into(), count.into(), Box::default());
        f.bottom = Bottom::Prompt { label, input, cursor: 2, shape, notice, popup, count };
        let caret = G.caret(&f, &CELLS).expect("a cursor");
        assert_eq!((caret.clip.x, caret.clip.x + caret.clip.width), clip);
        assert!(caret.rect.x >= clip.0 && caret.rect.x + caret.rect.width <= clip.1, "{caret:?}");
    }
    // 問いも収まらないほど狭くても、右の件数に重ならない
    let mut f = frame(None);
    f.bottom_rect.width = 10.;
    let (label, count, popup) = ("M-x ".into(), "1/2".into(), Box::default());
    let (input, shape) = (Box::default(), CursorShape::Block);
    f.bottom = Bottom::Prompt { label, input, cursor: 0, shape, notice: None, popup, count };
    assert_eq!(G.caret(&f, &CELLS).expect("a cursor").clip.width, 0.);
}
