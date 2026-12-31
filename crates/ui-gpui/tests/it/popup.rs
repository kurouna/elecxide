//! 候補の並び。元: elecxzy `components/Minibuffer.dom.test.ts`

use constants::ui::{FIELD_LINE_HEIGHT, MIN_POPUP_WIDTH, PADDING};
use editor::{Arrangement, Bottom, Cell, Cells, CursorShape, Frame, Popup, Rect, Row, Typeface};
use ui_gpui::layout::geometry::{CaretRow, Geometry, Hit};
use ui_gpui::layout::popup::PopupPlace;

const G: Geometry = Geometry { width: 100., height: 120., tab_scroll: 0. };
const CELLS: Cells = Cells { tab_width: 4 };
const TOP: f32 = 200. - FIELD_LINE_HEIGHT * 2.;

fn asking(popup: Popup) -> Frame {
    let bottom = Bottom::Prompt {
        label: "M-x ".into(),
        input: Box::new(Row::default()),
        cursor: 0,
        shape: CursorShape::Bar,
        notice: None,
        popup: Box::new(popup),
        count: "13/14".into(),
    };
    Frame {
        tabs: None,
        windows: Vec::new(),
        borders: Vec::new(),
        bottom,
        bottom_rect: Rect { x: 0., y: 200., width: 100., height: 28. },
        margin: 2.,
        bottom_margin: 3.,
    }
}

fn second_page() -> Popup {
    let items = vec!["one".into(), "two".into()];
    Popup { items, selected: Some(0), first: 12, total: 14, is_choice: true, ..Popup::default() }
}

/// 番号は、前の画面の分も数えたもの。
#[test]
fn a_candidate_is_hit_by_its_number() {
    let f = asking(second_page());
    let hit = |x, y| G.hit(&f, &CELLS, x, y);
    assert_eq!(hit(0., TOP), Some(Hit::Candidate(12)));
    assert_eq!(hit(99., TOP + FIELD_LINE_HEIGHT), Some(Hit::Candidate(13)));
    assert_eq!((hit(5., TOP - 1.), hit(5., 201.)), (None, None));
    assert!(hit(0., TOP).expect("hit").is_pressable(), "手の形になる");
    // 問いに添えた説明は、選べない
    let told = asking(Popup { is_choice: false, ..second_page() });
    assert_eq!(G.hit(&told, &CELLS, 5., TOP), None);
    assert!(G.choices(&asking(Popup::default())).is_none());
}

#[test]
fn the_count_is_at_the_right_end() {
    assert_eq!(G.count(&asking(second_page()), &CELLS), Some((92., "13/14")));
}

/// 名前も説明もキーも、重ならず、はみ出さず、切れたら分かる。
#[test]
fn parts_of_a_row_never_overlap() {
    let rect = Rect { x: 0., y: 0., width: 40., height: 20. };
    let place = PopupPlace { rect, line_height: 10., margin: 1. };
    let items = vec!["save".to_owned(), "a-very-long-name-of-a-command-indeed".to_owned()];
    let notes = vec![["Save the file".into(), "C-x C-s".into()], ["About".into(), String::new()]];
    let popup = Popup { items, notes, ..Popup::default() };
    let rows = place.rows(&popup, &CELLS);
    assert_eq!(rows[0].name, (1., "save".into()));
    assert_eq!(rows[0].tail, Some((32., "C-x C-s".into())));
    assert_eq!(rows[0].about, Some((23., "Save…".into())));
    assert_eq!(rows[1].name, (1., "a-very-long-name-…".into()), "説明に半分は残す");
    assert_eq!(rows[1].about, Some((23., "About".into())));
    let bare = Popup { notes: Vec::new(), ..popup };
    assert_eq!(place.rows(&bare, &CELLS)[1].name.1, "a-very-long-name-of-a-command-indeed");
    let narrow = PopupPlace { rect: Rect { width: 12., ..rect }, ..place };
    assert_eq!(narrow.rows(&bare, &CELLS)[1].name.1, "a-very-l…");
}

/// 候補は、離して置いた文字や大きい文字の中でも、カーソルのある所に出る。
#[test]
fn candidates_appear_at_the_cursor() {
    let cells = vec![Cell { start: 0, x: 0. }, Cell { start: 2, x: 20. }];
    let arrangement = Arrangement { size: 2., cells };
    let (text, shape) = ("a\tlink", CursorShape::Bar);
    let row = |y| CaretRow {
        text,
        arrangement: &arrangement,
        byte: 3,
        x: 5.,
        y,
        height: 10.,
        typeface: Typeface::Text(&[]),
        shape,
    };
    let popup = Popup { items: vec!["a".into(); 3], total: 3, ..Popup::default() };
    let place = |y, width| Geometry { width, ..G }.popup(&row(y), &popup, 10., &CELLS).rect;
    let width = MIN_POPUP_WIDTH + PADDING * 2.;
    assert_eq!(place(10., 200.), Rect { x: 27., y: 20., width, height: 30. });
    assert_eq!((place(100., 200.).y, place(10., width + 10.).x), (70., 10.), "はみ出さない");
    assert_eq!(place(10., 50.), Rect { x: 0., y: 20., width: 50., height: 30. });
    // ほかにも候補があれば、何番目かを出す段を足す
    let paged = Popup { first: 9, selected: Some(1), total: 128, ..popup.clone() };
    assert_eq!(Geometry { width: 200., ..G }.popup(&row(10.), &paged, 10., &CELLS).rect.height, 40.);
    assert_eq!(paged.count(), "11/128");
}
