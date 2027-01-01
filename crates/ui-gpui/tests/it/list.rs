//! サイドバーの一覧の飾りと、ポインタの下のもの。

use std::sync::Arc;

use constants::ui::{
    COUNT_HEIGHT, EDGE, HOVER, ICON_GAP, ICON_SIZE, LIST_THUMB_WIDTH, PILL_GAP, PILL_INSET, SECTION, SHADE,
};
use editor::{Cells, FileKind, Frame, Icon, Rect, Row, WindowFrame};
use gpui::SvgRenderer;
use style::{Color, Face, Part, Theme};
use testkit::Harness;
use ui_gpui::draw::{icons, pictures};
use ui_gpui::layout::geometry::Geometry;
use ui_gpui::layout::list::Pointed;
use ui_gpui::layout::rasters::Wanted;
use ui_gpui::speech::Speech;

const CELLS: Cells = Cells { tab_width: 4 };
const G: Geometry = Geometry { width: 400., height: 300., tab_scroll: 0. };

/// ファイルツリーを出した所。字の幅は 1、段の高さは 20 にする。
fn tree(h: &mut Harness) -> Frame {
    h.open("src/one.rs", "1|");
    h.open("a.txt", "a|");
    h.keys("C-c w k Space");
    let mut frame = h.frame();
    let w = frame.windows.iter_mut().find(|w| w.is_list).expect("a list");
    w.rect = Rect { x: 0., y: 0., width: 100., height: 300. };
    w.body = Rect { y: 20., height: 280., ..w.rect };
    (w.line_height, w.gutter, w.right, w.edge, w.hidden) = (20., 12., 13., 0., 0.);
    frame
}

fn list(frame: &Frame) -> &WindowFrame {
    frame.windows.iter().find(|w| w.is_list).expect("a list")
}

fn row_of<'f>(w: &'f WindowFrame, name: &str) -> (usize, &'f Row) {
    let found = w.rows.iter().enumerate().find(|(_, row)| row.text.trim_end().ends_with(name));
    found.unwrap_or_else(|| panic!("no {name}: {:?}", w.rows.iter().map(|r| &r.text).collect::<Vec<_>>()))
}

#[test]
fn the_ground_of_a_chosen_line_leaves_a_little_room() {
    let frame = tree(&mut Harness::new("|"));
    let w = list(&frame);
    assert_eq!(G.band(w, 1), Rect { x: 0., y: 40., width: 100., height: 20. });
    let (pill, band) = (G.pill(w, 1), G.band(w, 1));
    assert_eq!((pill.x - band.x, pill.y - band.y), (PILL_INSET, PILL_GAP));
    assert_eq!((band.width - pill.width, band.height - pill.height), (PILL_INSET * 2., PILL_GAP * 2.));
    let narrow = WindowFrame { body: Rect { width: 3., ..w.body }, ..w.clone() };
    assert!(G.pill(&narrow, 0).width >= 0.);
}

/// 絵は、名前の前の空きに入る。文字の置き場所は動かない。
#[test]
fn an_icon_sits_before_the_name() {
    let frame = tree(&mut Harness::new("|"));
    let w = list(&frame);
    let (at, row) = row_of(w, "one.rs");
    let name = 12. + row.text.find("one").expect("name") as f32;
    let icon = G.file_icon(w, at, row, &CELLS).expect("an icon");
    assert_eq!((icon.x + icon.width + ICON_GAP, icon.width), (name, ICON_SIZE));
    assert!(icon.y > G.row_y(w, at) && icon.y + icon.height < G.row_y(w, at) + w.line_height);
    let scrolled = Row { scroll_x: 7., ..row.clone() };
    assert_eq!(G.file_icon(w, at, &scrolled, &CELLS).expect("an icon").x, icon.x - 7., "文字と一緒に送る");
    let (folder, row) = row_of(w, "src");
    assert_eq!(G.file_icon(w, folder, row, &CELLS), None, "フォルダには開け閉めの印がある");
}

#[test]
fn guides_come_down_from_the_marks_above() {
    let frame = tree(&mut Harness::new("|"));
    let w = list(&frame);
    let guides = |name| G.guides(w, row_of(w, name).1, &CELLS);
    assert_eq!(guides("src"), [12.]);
    assert_eq!(guides("one.rs"), [12., 14.], "印の幅は 1 で、深さ 1 つは 2");
    assert!(G.guides(w, &w.rows[0], &CELLS).is_empty());
    let note = Row { item: None, ..row_of(w, "one.rs").1.clone() };
    assert_eq!(G.guides(w, &note, &CELLS), [12., 14.], "項目でない行でも途切れない");
}

#[test]
fn only_a_count_has_a_badge() {
    let frame = tree(&mut Harness::new("|"));
    let w = list(&frame);
    let mut row = w.rows[0].clone();
    row.tail = Some(("7".into(), Face::Comment));
    assert_eq!(G.count_badge(w, 0, &row, &CELLS), None);
    row.item.as_mut().expect("item").is_count = true;
    let badge = G.count_badge(w, 0, &row, &CELLS).expect("a badge");
    assert_eq!((badge.width, badge.height), (COUNT_HEIGHT, COUNT_HEIGHT), "1 桁なら丸い");
    let (x, _) = G.tail(w, &row, &CELLS).expect("tail");
    assert_eq!(badge.x + badge.width / 2., x + 0.5, "文字を真ん中に囲む");
}

#[test]
fn the_pointer_finds_items_and_the_thumb() {
    let mut frame = tree(&mut Harness::new("|"));
    let id = list(&frame).id;
    let item = |row| Some(Pointed::Item { window: id, row });
    assert_eq!(G.pointed(&frame, 50., 25.), item(0));
    assert_eq!(G.pointed(&frame, 50., 45.), item(1));
    assert_eq!(G.pointed(&frame, 50., 5.), None, "題");
    assert_eq!(G.pointed(&frame, 50., 290.), None, "最後の段より下");
    assert_eq!(G.pointed(&frame, 200., 45.), None, "本文");
    let w = frame.windows.iter_mut().find(|w| w.is_list).expect("a list");
    w.scroll = Some((0.5, 0.));
    w.rows[1].item = None;
    assert_eq!(G.pointed(&frame, 50., 45.), None, "項目でない段");
    assert_eq!(G.pointed(&frame, 95., 45.), Some(Pointed::Thumb(id)));
    assert_eq!(G.pointed(&frame, 95., 290.), None, "つまみの外");
    let thumb = G.drawn_thumb(list(&frame)).expect("a thumb");
    assert_eq!(thumb.width, LIST_THUMB_WIDTH);
    assert!(thumb.x >= G.pill(list(&frame), 0).x + G.pill(list(&frame), 0).width, "選んだ行に掛からない");
}

/// 上の段が途中から見えているときも、見えている所で決まる。
#[test]
fn the_pointer_follows_a_line_cut_at_the_top() {
    let mut frame = tree(&mut Harness::new("|"));
    let w = frame.windows.iter_mut().find(|w| w.is_list).expect("a list");
    (w.edge, w.hidden) = (4., 0.5);
    let w = list(&frame);
    for row in 0..w.rows.len() {
        let pill = G.pill(w, row);
        let (top, bottom) = (pill.y.max(w.body.y), pill.y + pill.height - 1.);
        for y in [top, bottom] {
            assert_eq!(G.pointed(&frame, 50., y), Some(Pointed::Item { window: w.id, row }));
        }
    }
}

/// 引いている間は、つまみから外れても濃いまま。本文のつまみは、いつも変えない。
#[test]
fn only_the_thumb_of_a_list_is_held() {
    let frame = tree(&mut Harness::new("|"));
    let (lists, texts): (Vec<_>, Vec<_>) = frame.windows.iter().partition(|w| w.is_list);
    assert!(!lists.is_empty() && !texts.is_empty());
    assert!(lists.iter().all(|w| G.held(&frame, w.id) == Some(Pointed::Thumb(w.id))));
    assert!(texts.iter().all(|w| G.held(&frame, w.id).is_none()));
}

/// 選んだ行、見出しの帯、ポインタの行を、どの配色でも見分けられる。
#[test]
fn grounds_can_be_told_apart_in_every_theme() {
    for name in Theme::names() {
        let theme = Theme::named(name);
        let (ground, ink) = (theme.color(Part::Background), theme.color(Part::Foreground));
        let band = ground.under(ink.faded(SECTION));
        let hover = ground.under(ink.faded(HOVER));
        let chosen = theme.style(Face::Selected).background.expect(name);
        let inactive = theme.style(Face::CurrentLine).background.expect(name);
        // 打っていない一覧の選んだ行は、地の色でなく縁で見分ける
        let edge = |ground: Color| ground.under(inactive).under(ink.faded(EDGE));
        for (what, a, b, least) in [
            ("帯", band, ground, 1.05),
            ("ポインタの行", hover, ground, 1.05),
            ("選んだ見出し", band.under(chosen), band, 1.15),
            ("打っていない一覧の縁", edge(ground), ground, 1.2),
            ("打っていない一覧の見出しの縁", edge(band), band, 1.2),
            ("件数を囲む所", band.under(ink.faded(SHADE)), band, 1.1),
        ] {
            let seen = a.contrast(b);
            assert!(seen >= least, "{name} の{what}: {seen}");
        }
    }
}

/// 手前に候補の一覧があれば、その下の行は目立たせない。
#[test]
fn what_is_covered_is_not_pointed_at() {
    let mut h = Harness::new("|");
    let before = tree(&mut h);
    h.keys("M-x");
    let prompt = h.frame();
    let frame = Frame {
        bottom: prompt.bottom,
        bottom_rect: Rect { x: 0., y: 60., width: 400., height: 20. },
        ..before.clone()
    };
    assert!(G.pointed(&before, 50., 45.).is_some());
    assert_eq!(G.pointed(&frame, 50., 45.), None);
}

/// 読み上げるのは行の文字だけで、飾りのために文字を足していない。
#[test]
fn decorations_are_not_read_aloud() {
    let frame = tree(&mut Harness::new("|"));
    let w = list(&frame);
    let line = w.rows[w.cursor.expect("cursor").row].text.clone();
    assert_eq!(Speech::of(&frame).line, line);
    assert_eq!(line.trim_start(), "▾ src");
}

/// 絵は埋め込んであるので、壊れていても動かすまで分からない。
#[test]
fn every_icon_can_be_drawn() {
    let files = FileKind::ALL.map(|kind| icons::of_file(kind).0);
    let drawings = [icons::of(Icon::Pin), icons::of(Icon::Pinned)].into_iter().chain(files);
    let mut names = Vec::new();
    for (name, data) in drawings {
        let picture = Arc::new(editor::Picture::read(data).expect(name));
        let want = Wanted { picture, width: 16, height: 16 };
        let image = pictures::make(&want, SvgRenderer::new(Arc::new(()))).expect(name);
        let inked = image.as_bytes(0).expect(name).chunks(4).filter(|pixel| pixel[3] > 0).count();
        assert!((20..200).contains(&inked), "{name}: {inked}");
        names.push(name);
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), FileKind::ALL.len() + 2, "画素は名前で使い回すので、同じ名前は付けられない");
}

/// どれだけ狭くても、飾りの大きさは負にならず、一覧より左へ出ない。
#[test]
fn a_very_narrow_list_has_sound_places() {
    let frame = tree(&mut Harness::new("|"));
    let whole = list(&frame);
    for width in [0., 1., 5., 20., 40.] {
        let body = Rect { width, ..whole.body };
        let w = WindowFrame { rect: Rect { width, ..whole.rect }, body, ..whole.clone() };
        for (n, row) in w.rows.iter().enumerate() {
            let mut row = row.clone();
            row.tail = Some(("1234".into(), Face::Comment));
            row.item.iter_mut().for_each(|item| item.is_count = true);
            let places = [Some(G.band(&w, n)), Some(G.pill(&w, n)), G.count_badge(&w, n, &row, &CELLS)];
            for place in places.into_iter().flatten() {
                assert!(place.width >= 0. && place.height >= 0. && place.x.is_finite(), "{width}: {place:?}");
            }
            assert!(G.guides(&w, &row, &CELLS).iter().all(|x| x.is_finite() && *x >= 0.));
            let _ = G.file_icon(&w, n, &row, &CELLS);
        }
        for x in [0., width / 2., width, 100.] {
            let frame = Frame { windows: vec![w.clone()], ..frame.clone() };
            let _ = G.pointed(&frame, x, 30.);
        }
    }
}
