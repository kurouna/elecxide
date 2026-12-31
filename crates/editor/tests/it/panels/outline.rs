//! アウトライン。元: elecxzy `hooks/useOutlineSidebar*.test.ts`、`components/OutlineSidebar*.dom.test.tsx`

use editor::{BufferId, HostEvent, Input, Sizes, Symbol, WindowFrame, tail_room};
use proptest::prelude::*;
use style::Face;
use testkit::{Harness, SIZES};

fn symbol(name: &str, start: usize, depth: usize) -> Symbol {
    Symbol { name: name.into(), kind: "h1", face: Face::Heading, start, depth }
}

/// 今の本文の見出しを届ける。
fn tell(h: &mut Harness, buffer: BufferId, symbols: Option<Vec<Symbol>>) {
    let seq = h.editor.buffer_of(buffer).expect("buffer").log().seq();
    let _ = h.send(Input::Host(HostEvent::Outlined { buffer, seq, symbols }));
}

fn panel(h: &Harness) -> WindowFrame {
    h.frame().windows.into_iter().find(|w| w.is_panel).expect("panel")
}

fn lines(h: &Harness) -> Vec<String> {
    panel(h).rows.into_iter().map(|r| r.text).collect()
}

fn line(h: &Harness) -> String {
    let w = panel(h);
    w.rows[w.cursor.expect("cursor").row].text.trim().to_owned()
}

/// `C-c o` でアウトラインを選んでいる。カーソルは B の下。
fn outlined() -> (Harness, BufferId) {
    let mut h = Harness::new("# A\na\n## B\n|b\n## C\nc\n# D\n");
    assert_eq!(h.editor.outlined(), None, "出していなければ求めない");
    h.keys("C-c o");
    let id = h.editor.outlined().expect("wanted");
    let found = [("A", 0, 0), ("B", 6, 1), ("C", 13, 1), ("D", 20, 0)];
    tell(&mut h, id, Some(found.map(|(name, at, depth)| symbol(name, at, depth)).into()));
    (h, id)
}

#[test]
fn headings_are_a_tree() {
    let (mut h, _) = outlined();
    assert_eq!(lines(&h), ["▾ A", "    B", "    C", "  D"]);
    assert_eq!(line(&h), "B", "カーソルのある見出し");
    assert_eq!(panel(&h).rows[0].tail, Some(("h1".into(), Face::Comment)));
    h.keys("h h");
    assert_eq!((lines(&h), line(&h)), (vec!["▸ A".to_owned(), "  D".into()], "▸ A".into()));
    h.keys("Space l Enter");
    assert!(h.editor.outlined().is_none(), "選んだら閉じる");
    assert_eq!(h.state(), "# A\na\n|## B\nb\n## C\nc\n# D\n");
}

#[test]
fn the_line_follows_the_cursor() {
    let (mut h, id) = outlined();
    h.keys("s C-x o C-n");
    assert_eq!(line(&h), "C");
    h.keys("M->");
    assert_eq!(line(&h), "D");
    h.keys("M-< C-c o h C-x o C-n C-n C-n");
    assert_eq!((lines(&h).len(), line(&h).as_str()), (2, "▸ A"), "閉じていれば、見えている上の見出し");

    // 打って位置がずれても、次が届くまで今の一覧を使える
    h.keys("M-<");
    h.type_text("xx");
    h.keys("C-c o Enter");
    assert_eq!(h.editor.view().cursor(), 2);
    let old = Input::Host(HostEvent::Outlined { buffer: id, seq: 0, symbols: Some(Vec::new()) });
    h.keys("C-c o");
    let _ = h.send(old);
    assert_eq!(lines(&h).len(), 2, "古い版の見出しは使わない");
}

#[test]
fn looking_and_giving_up() {
    let (mut h, _) = outlined();
    h.keys("C-n Space");
    assert_eq!(h.editor.outlined().map(|_| line(&h)), Some("C".into()), "見るだけなら残る");
    h.keys("Escape");
    assert_eq!(h.state(), "# A\na\n## B\n|b\n## C\nc\n# D\n", "やめれば元の所へ戻る");
}

#[test]
fn text_without_headings_says_so() {
    let (mut h, id) = outlined();
    tell(&mut h, id, Some(Vec::new()));
    assert_eq!(lines(&h), ["Nothing to list here"]);
    tell(&mut h, id, None);
    assert_eq!(lines(&h), ["No outline for this kind of text"]);
    h.keys("Enter");
    assert_eq!(h.message(), "Nothing to visit on this line");
}

proptest! {
    #[test]
    fn any_tree_can_be_opened_and_closed(
        depths in prop::collection::vec(0..5usize, 1..12),
        keys in prop::collection::vec(prop::sample::select(vec!["h", "Space", "C-n", "C-p", "g", "s", "C-x o"]), 0..30),
    ) {
        let mut h = Harness::new("|a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl");
        h.keys("C-c o");
        let id = h.editor.outlined().expect("wanted");
        let mut above = 0;
        let symbols = depths.iter().enumerate().map(|(i, depth)| {
            let depth = if i == 0 { 0 } else { *depth.min(&(above + 1)) };
            above = depth;
            symbol("x", i * 2, depth)
        });
        tell(&mut h, id, Some(symbols.collect()));
        for key in keys {
            h.keys(key);
            let w = panel(&h);
            prop_assert!(w.line_count <= depths.len());
            prop_assert!(w.cursor.is_some());
        }
    }
}

/// 裏で調べている間に打てば、届いた見出しの位置はもうずれている。
#[test]
fn headings_of_an_older_text_are_dropped() {
    let (mut h, id) = outlined();
    let seq = h.editor.buffer_of(id).expect("buffer").log().seq();
    h.keys("C-x o").type_text("x");
    let symbols = Some(vec![symbol("old", 0, 0)]);
    let _ = h.send(Input::Host(HostEvent::Outlined { buffer: id, seq, symbols }));
    assert!(!lines(&h).iter().any(|l| l.contains("old")), "{:?}", lines(&h));
    tell(&mut h, id, Some(vec![symbol("new", 0, 0)]));
    assert_eq!(lines(&h), ["  new"]);
}

/// 長い見出しの中のカーソルは、右の端に寄せた文字の下に隠れない。
#[test]
fn the_cursor_is_not_under_what_is_at_the_right() {
    let mut h = Harness::new("|# A\n");
    h.keys("C-c o");
    let id = h.editor.outlined().expect("wanted");
    tell(&mut h, id, Some(vec![Symbol { kind: "an-interface", ..symbol(&"x".repeat(100), 0, 0) }]));
    let shown = |h: &Harness| {
        let w = panel(h);
        let (cursor, end) = (w.cursor.expect("cursor"), w.rect.width - w.right);
        let row = &w.rows[cursor.row];
        let tail = row.tail.as_ref().map_or(0, |(tail, _)| tail.len()) as f32;
        let tail = tail.min(tail_room(w.body, w.right));
        (w.gutter + cursor.byte as f32 - row.scroll_x, end - tail)
    };
    h.keys("C-e");
    let (x, end) = shown(&h);
    assert!(x < end && panel(&h).rows[0].scroll_x > 0., "{x} {end}");
}

/// 一覧の行の高さは、本文と違う。画面に入る段は、一覧の高さで数える。
#[test]
fn a_list_scrolls_by_its_own_height() {
    let mut h = Harness::new("|# A\n");
    let sizes = Sizes { list_line: 3., ..SIZES };
    let _ = h.send(Input::Resize { width: 80., height: 24., line_height: 1., sizes });
    h.keys("C-c o");
    let id = h.editor.outlined().expect("wanted");
    tell(&mut h, id, Some((0..30).map(|n| symbol(&format!("h{n}"), 0, 0)).collect()));
    for _ in 0..29 {
        h.keys("C-n");
        let w = panel(&h);
        let bottom = (w.cursor.expect("cursor").row as f64 + 1. - f64::from(w.hidden)) * 3.;
        assert!(bottom <= f64::from(w.body.height), "{bottom} {}", w.body.height);
    }
    assert_eq!(line(&h), "h29");
}
