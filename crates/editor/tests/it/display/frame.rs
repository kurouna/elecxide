//! 表示する内容と、巨大ファイルのスクロール。元: elecxzy `utils/{modeLine,bracketUtils,editorGeometry,longLineWindow}.test.ts`

use constants::display::COLUMN_SCAN_BYTES;
use editor::{Bottom, Cursor, CursorShape, HostEvent, Input, Preedit, Rect, Sizes, WindowFrame};
use proptest::prelude::*;
use settings::Settings;
use style::Face;
use testkit::{Harness, SIZES};

fn window(h: &Harness) -> WindowFrame {
    h.frame().windows.remove(0)
}

fn scroll(h: &mut Harness, rows: f64) {
    let window = h.window();
    let _ = h.send(Input::Scroll { window, rows });
}

fn top(h: &Harness) -> f64 {
    let w = window(h);
    w.rows[0].line as f64 + f64::from(w.hidden)
}

fn lines(n: usize) -> String {
    (0..n).map(|i| format!("line {i}\n")).collect()
}

#[test]
fn only_visible_rows_are_built() {
    let h = Harness::new(&lines(100_000));
    let w = window(&h);
    assert_eq!((w.rows.len(), w.rows[0].text.as_str()), (24, "line 0"));
}

#[test]
fn scrolling_moves_the_same_way_in_any_size() {
    let mut moves = Vec::new();
    for n in [100, 10_000, 1_000_000] {
        let mut h = Harness::new(&lines(n));
        let mut seen = Vec::new();
        for rows in [0.25, 0.25, 3., 7.75, -2.5] {
            scroll(&mut h, rows);
            seen.push(top(&h));
        }
        moves.push(seen);
    }
    assert_eq!(moves[0], [0.25, 0.5, 3.5, 11.25, 8.75]);
    assert!(moves.iter().all(|m| *m == moves[0]), "{moves:?}");
}

#[test]
fn small_steps_add_up_far_down_the_file() {
    let mut h = Harness::new(&lines(1_000_000));
    let id = h.window();
    let _ = h.send(Input::ScrollTo { window: id, progress: 0.75 });
    let start = top(&h);
    for _ in 0..1000 {
        scroll(&mut h, 1. / 16.);
    }
    assert!((top(&h) - start - 62.5).abs() < 1e-3, "{} {}", start, top(&h));
}

#[test]
fn the_scrollbar_reaches_both_ends() {
    let mut h = Harness::new(&lines(1000));
    let id = h.window();
    for progress in [0., 0.3, 1.] {
        let _ = h.send(Input::ScrollTo { window: id, progress });
        let (size, now) = window(&h).scroll.expect("long file");
        assert!((now - progress).abs() < 1e-6 && size > 0. && size < 1.);
    }
    assert_eq!(window(&h).rows.last().map(|r| r.line), Some(1000), "末尾まで見える");
    assert_eq!(window(&Harness::new("short")).scroll, None);
}

#[test]
fn scrolling_leaves_the_cursor_until_a_key() {
    let mut h = Harness::new(&format!("|{}", lines(500)));
    scroll(&mut h, 100.);
    assert_eq!((h.editor.view().cursor(), window(&h).cursor), (0, None));
    h.keys("C-f");
    assert_eq!(window(&h).cursor, Some(Cursor { row: 0, byte: 1, shape: CursorShape::Bar }));
}

#[test]
fn edits_above_do_not_move_what_you_see() {
    let mut h = Harness::new(&format!("|{}", lines(500)));
    h.keys("C-x 2 C-x o");
    h.keys("M-g g 3 0 0 Enter C-l C-x o");
    let seen = |h: &Harness| h.frame().windows[1].rows[0].text.clone();
    let before = seen(&h);
    h.keys("Enter Enter Enter C-k C-k");
    assert_eq!(seen(&h), before);
}

#[test]
fn a_very_long_line_is_cut() {
    let mut h = Harness::new(&format!("|{}", "あいうえお".repeat(100_000)));
    h.keys("C-e");
    let w = window(&h);
    let (row, cursor) = (&w.rows[0], w.cursor.expect("visible"));
    assert!(row.text.len() <= constants::display::MAX_ROW_BYTES && row.start > 1_000_000);
    assert_eq!(cursor.byte, row.text.len());
    assert!(row.scroll_x > 0.);
}

#[test]
fn the_mode_line() {
    let mut h = Harness::new("あ|");
    let m = window(&h).mode_line;
    assert_eq!((m.line, m.column, m.line_ending, m.language), (1, Some(3), "LF", "Text"));
    h.type_text("x");
    assert!(window(&h).mode_line.is_modified);
}

fn faces(h: &Harness, face: Face) -> Vec<(usize, std::ops::Range<usize>)> {
    let rows = window(h).rows.into_iter();
    rows.flat_map(|r| r.spans.into_iter().filter(|(_, f)| *f == face).map(move |(s, _)| (r.line, s)))
        .collect()
}

#[test]
fn matching_brackets() {
    assert_eq!(faces(&Harness::new("|(a[b])"), Face::Paren), [(0, 0..1), (0, 5..6)]);
    assert_eq!(faces(&Harness::new("(\n)|"), Face::Paren), [(0, 0..1), (1, 0..1)]);
    assert_eq!(faces(&Harness::new("|「あ」"), Face::Paren), [(0, 0..3), (0, 6..9)]);
    assert_eq!(faces(&Harness::new("|(a"), Face::ParenMismatch), [(0, 0..1)]);
    assert_eq!(faces(&Harness::new("a|b"), Face::Paren), []);
    assert_eq!(faces(&Harness::new("f(a)|(b)"), Face::Paren), [(0, 3..4), (0, 1..2)], "打ち終えたばかりの方");
}

#[test]
fn the_region_spans_rows() {
    assert_eq!(faces(&Harness::new("a¦b\ncd\ne|f"), Face::Region), [(0, 1..2), (1, 0..2), (2, 0..1)]);
    let rows = window(&Harness::new("a¦\n\nb|")).rows;
    assert_eq!(rows.iter().map(|r| r.region_continues).collect::<Vec<_>>(), [true, true, false]);
}

#[test]
fn colours_move_with_edits_until_new_ones_arrive() {
    let mut h = Harness::new("|let x");
    let (buffer, _) = h.editor.visible_ranges(&h.host).remove(0);
    let seq = h.editor.buffer().log().seq();
    let spans = vec![(0..3, Face::Keyword)];
    let _ = h.send(Input::Host(HostEvent::Highlighted { buffer, seq, language: "Text", spans }));
    h.type_text("  ");
    assert_eq!(faces(&h, Face::Keyword), [(0, 2..5)]);
}

#[test]
fn line_numbers_make_room() {
    let h = Harness::with_settings(Settings { line_numbers: true, ..Settings::default() });
    let w = window(&h);
    assert_eq!((w.rows[0].number, w.gutter), (Some(1), 5.));
}

proptest! {
    /// どこへどう動かしても、上端は範囲の中で、カーソルは打鍵のあと必ず見える。
    #[test]
    fn the_view_stays_inside(n in 0..200usize, moves in prop::collection::vec((0..5usize, -300f64..300.), 0..30)) {
        let mut h = Harness::new(&lines(n));
        for (kind, amount) in moves {
            match kind {
                0 => { scroll(&mut h, amount); }
                1 => { let window = h.window(); let _ = h.send(Input::ScrollTo { window, progress: amount / 100. }); }
                2 => { h.keys("C-v"); }
                3 => { h.keys("M-v"); }
                _ => { h.keys(if amount > 0. { "M->" } else { "M-<" }); }
            }
            let w = window(&h);
            prop_assert!((0. ..1.).contains(&w.hidden) && !w.rows.is_empty());
        }
        h.keys("C-f");
        prop_assert!(window(&h).cursor.is_some());
    }
}

/// とても長い行では桁を数えない。1 文字動くたびに行の全部を読むことになる。
#[test]
fn the_column_is_unknown_far_into_a_huge_line() {
    let mut h = Harness::new(&format!("|{}", "x".repeat(COLUMN_SCAN_BYTES + 10)));
    let column = |h: &Harness| h.frame().windows[0].mode_line.column;
    assert_eq!(column(&h), Some(1));
    h.keys("C-e");
    assert_eq!(column(&h), None);
}

/// 帯の高さと余白は描く側が決め、本文の文字の大きさでは変わらない。
#[test]
fn the_bars_do_not_grow_with_the_text() {
    let mut h = Harness::with_settings(Settings { show_file_tabs: true, ..Settings::default() });
    h.open("a.txt", "|text");
    for line_height in [12., 21., 60.] {
        let sizes = Sizes {
            tabs: 34.,
            mode_line: 28.,
            bottom: 27.,
            bottom_margin: 8.,
            text_margin: 5.,
            text_edge: 4.,
            list_line: 1.,
            list_margin: 1.,
        };
        let _ = h.send(Input::Resize { width: 800., height: 600., line_height, sizes });
        let f = h.frame();
        let w = &f.windows[0];
        assert_eq!((f.tabs.expect("tabs").rect.height, w.rect.height - w.body.height), (34., 28.));
        assert_eq!(f.bottom_rect, Rect { x: 0., y: 573., width: 800., height: 27. });
        assert_eq!((f.bottom_margin, f.margin, w.gutter, w.edge), (8., 5., 5., 4.));
    }
}

/// 上の余白を押しても 1 つ上の段には行かず、末尾まで動いても下に余白が残る。
#[test]
fn text_keeps_away_from_the_upper_and_lower_edges() {
    let text: String = (0..100).map(|i| format!("{i}\n")).collect();
    let mut h = Harness::new(&format!("|{text}"));
    let _ = h.send(Input::Resize {
        width: 80.,
        height: 400.,
        line_height: 20.,
        sizes: Sizes { text_edge: 6., ..SIZES },
    });
    (0..60).for_each(|_| _ = h.keys("C-n"));
    let w = h.frame().windows.remove(0);
    let row = w.cursor.expect("cursor").row as f32;
    assert_eq!(w.edge, 6.);
    let end = w.edge + (row + 1. - w.hidden) * 20.;
    assert_eq!(end, w.body.height - w.edge, "最後の段は、下の余白の手前で終わる");
    let window = h.window();
    let _ = h.send(Input::Scroll { window, rows: -40. });
    let first = h.frame().windows[0].rows[0].line;
    let _ = h.send(Input::Click { window, x: 2., y: 1., extend: false, clicks: 1 });
    assert_eq!(h.editor.buffer().text().line_of(h.editor.view().cursor()), first);
}

/// 上書きの間は、いつもと違う形になる。変換中の文字にはかぶせない。
#[test]
fn the_shape_of_the_cursor() {
    use CursorShape::{Bar, Block, Underline};
    for (chosen, overwriting) in [(Bar, Block), (Block, Underline), (Underline, Block)] {
        let mut h = Harness::with_settings(Settings { cursor_shape: chosen, ..Settings::default() });
        let shape = |h: &Harness| window(h).cursor.expect("見える").shape;
        assert_eq!(shape(&h), chosen);
        h.command("toggle-overwrite-mode");
        assert_eq!(shape(&h), overwriting);
        let preedit = Preedit { text: "かな".into(), ..Preedit::default() };
        let _ = h.send(Input::Preedit(preedit.clone()));
        assert_eq!(shape(&h), Bar);
        let _ = h.send(Input::Preedit(Preedit::default()));
        h.keys("C-x 3");
        let shapes = |h: &Harness| {
            h.frame().windows.iter().map(|w| w.cursor.expect("見える").shape).collect::<Vec<_>>()
        };
        let _ = h.send(Input::Preedit(preedit.clone()));
        assert_eq!(shapes(&h), [Bar, overwriting], "打っているペインだけ");
        let _ = h.send(Input::Preedit(Preedit::default()));
        h.keys("M-x");
        let _ = h.send(Input::Preedit(preedit));
        assert_eq!(shapes(&h), [overwriting; 2], "入力欄に打っている");
        assert!(matches!(h.frame().bottom, Bottom::Prompt { shape: Bar, .. }));
        let _ = h.send(Input::Preedit(Preedit::default()));
        assert!(
            matches!(h.frame().bottom, Bottom::Prompt { shape, .. } if shape == chosen),
            "入力欄は上書きしない"
        );
    }
}

/// 長い行は一部だけを出す。どの文字の上でも、カーソルはその中にある。
#[test]
fn the_cursor_of_a_long_line_is_always_shown() {
    let mut h = Harness::default();
    for lead in 0..3 {
        let line = "a".repeat(lead) + &"あ".repeat(1000) + &"a".repeat(6000);
        for at in (3900..4200).chain(6000..6300).chain(8100..8300) {
            let at = line.floor_char_boundary(at);
            h.open("long.txt", &format!("{}|{}", &line[..at], &line[at..]));
            let frame = h.frame();
            let w = frame.windows.iter().find(|w| w.is_active).expect("window");
            let cursor = w.cursor.expect("cursor");
            assert!(w.rows[cursor.row].text.is_char_boundary(cursor.byte), "{lead} {at}: {}", cursor.byte);
        }
    }
}

/// 遠すぎて探しきれない括弧は、相手が無いとは言わない。
#[test]
fn a_bracket_too_far_to_look_for_is_not_a_mismatch() {
    let far = "a".repeat(constants::display::BRACKET_SCAN_BYTES + 10);
    for marked in [format!("|({far})"), format!("({far})|")] {
        let h = Harness::new(&marked);
        assert_eq!((faces(&h, Face::Paren), faces(&h, Face::ParenMismatch)), (vec![], vec![]));
    }
}
