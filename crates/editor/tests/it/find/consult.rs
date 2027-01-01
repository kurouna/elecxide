//! 元: elecxzy `utils/consultLineUtils.test.ts`、`keybinds/ConsultLineCommands.test.ts`

use constants::listing::CONSULT_MAX_LINES;
use editor::{Bottom, Input, Popup};
use style::Face;
use testkit::{Harness, SIZES};

const SOURCE: &str = "alpha beta\n\n  \nBeta gamma|\n日本 beta alpha\nend";

fn popup(h: &Harness) -> Popup {
    match h.frame().bottom {
        Bottom::Prompt { popup, .. } => *popup,
        other => panic!("{other:?}"),
    }
}

fn line(h: &Harness) -> usize {
    h.editor.buffer().text().line_of(h.editor.view().cursor()) + 1
}

#[test]
fn lines_are_offered_from_the_cursor() {
    let mut h = Harness::new(SOURCE);
    h.keys("M-s l");
    let p = popup(&h);
    assert_eq!(
        p.items,
        ["1: alpha beta", "4: Beta gamma", "5: 日本 beta alpha", "6: end"],
        "空の行は出さない"
    );
    assert_eq!(p.selected, Some(1));
    h.keys("Enter");
    assert_eq!(line(&h), 4);
}

#[test]
fn words_narrow_the_lines_and_show_the_first() {
    let mut h = Harness::new(SOURCE);
    h.keys("M-s l").type_text("beta alpha");
    assert_eq!(popup(&h).items, ["1: alpha beta", "5: 日本 beta alpha"], "語の順は問わない");
    assert_eq!((popup(&h).selected, line(&h)), (Some(0), 1), "確定する前に見せる");
    h.keys("C-n");
    assert_eq!(line(&h), 5);
    let frame = h.frame();
    assert!(frame.windows[0].rows[4].spans.contains(&(7..11, Face::CurrentMatch)));
    h.keys("Enter");
    assert_eq!(h.state(), "alpha beta\n\n  \nBeta gamma\n日本 |beta alpha\nend");
    h.keys("C-u C-Space");
    assert_eq!(h.state(), SOURCE, "マークで戻れる");
}

#[test]
fn case_matters_only_when_typed() {
    let mut h = Harness::new(SOURCE);
    h.keys("M-s l").type_text("Beta");
    assert_eq!(popup(&h).items, ["4: Beta gamma"]);
    // 大文字は、打った語にだけ効く
    let mut h = Harness::new("Foo BAR|\nfoo bar");
    h.keys("M-s l").type_text("Foo bar");
    assert_eq!(popup(&h).items, ["1: Foo BAR"]);
}

#[test]
fn the_number_is_not_searched() {
    let mut h = Harness::new(SOURCE);
    h.keys("M-s l").type_text("4").keys("Enter");
    assert_eq!(popup(&h).items, [""; 0]);
    assert!(matches!(h.frame().bottom, Bottom::Prompt { notice: Some(n), .. } if n == "[No match]"));
    assert_eq!(line(&h), 4, "合う行が無い間は、始めた所にいる");
}

#[test]
fn quitting_goes_back() {
    let many: String = (1..=200).map(|n| format!("line {n}\n")).collect();
    let mut h = Harness::new(&format!("|{many}"));
    h.keys("C-u 5 C-n M-s l").type_text("150");
    assert_eq!(line(&h), 150);
    assert!(h.frame().windows[0].rows[0].line > 5);
    h.keys("C-g");
    assert_eq!((line(&h), h.frame().windows[0].rows[0].line, h.message()), (6, 0, "Quit"));
    h.keys("M-s l").type_text("150").keys("C-a C-k");
    assert_eq!(line(&h), 6, "消し切ったら始めた所から");
}

#[test]
fn only_so_many_lines_are_offered() {
    let many = "x\n".repeat(CONSULT_MAX_LINES * 3);
    let mut h = Harness::new(&format!("{many}|{many}"));
    h.keys("M-s l");
    let p = popup(&h);
    assert_eq!(p.total, CONSULT_MAX_LINES);
    assert_eq!(p.items[p.selected.expect("selected")], format!("{}: x", CONSULT_MAX_LINES * 3 + 1));
    h.type_text("x");
    assert_eq!((popup(&h).total, line(&h)), (CONSULT_MAX_LINES, 1));
}

#[test]
fn a_blank_buffer_has_no_lines() {
    let mut h = Harness::new(" \n|\n");
    h.keys("M-s l");
    assert_eq!((h.message(), h.editor.prompt()), ("No lines to select", None));
}

#[test]
fn a_line_can_be_given_by_number() {
    let mut h = Harness::new(SOURCE);
    h.execute("consult-line", &["5"]);
    assert_eq!(line(&h), 5);
}

#[test]
fn labels_take_over_the_first_word() {
    let mut h = Harness::new(SOURCE);
    h.keys("M-s l").type_text("be al").keys("C-'");
    assert_eq!(h.editor.prompt(), None);
    h.keys("b");
    assert_eq!(h.state(), "alpha beta\n\n  \n|Beta gamma\n日本 beta alpha\nend");
}

/// Tab で、見えていない値 (`4:0-4`) が入ることはない。
#[test]
fn tab_never_writes_what_is_not_shown() {
    for (typed, at) in [("gamma", 4), ("beta", 4), ("", 5)] {
        let mut h = Harness::new(SOURCE);
        h.keys("M-s l").type_text(typed).keys("Tab");
        assert_eq!(h.editor.prompt().map(|(_, input)| input), Some(typed.to_owned()));
        assert_eq!(line(&h), at, "次の候補へ");
    }
}

/// 選んでいる行は、候補の並びの裏に隠れない。低いペインでは、並びの方を短くする。
#[test]
fn the_line_shown_is_not_behind_the_list() {
    let text: String = (1..=200).map(|n| format!("line {n}\n")).collect();
    let below = "C-x 2 C-x o";
    for (height, split) in [(40., ""), (24., ""), (12., ""), (40., "C-x 2"), (40., below), (20., below)] {
        for start in ["M-<", "M->"] {
            let mut h = Harness::new(&format!("|{text}"));
            let _ = h.send(Input::Resize { width: 80., height, line_height: 1., sizes: SIZES });
            for key in split.split_whitespace().chain([start]) {
                h.keys(key);
            }
            let before = first(&h);
            h.keys("M-s l").type_text("line");
            for key in ["", "C-n", "C-n", "C-v", "C-v", "C-v", "M-v", "C-p", "C-p C-p C-p"] {
                if !key.is_empty() {
                    h.keys(key);
                }
                let (bottom, list) = shown(&h);
                assert!(bottom <= list, "{height} {split:?} {start} {key:?}: {bottom} {list}");
            }
            assert_eq!(first(h.keys("C-g")), before, "やめれば、元の所");
        }
    }
}

/// 選ぶ行がもう見えていれば、画面を動かさない。
#[test]
fn a_line_in_sight_does_not_move_the_screen() {
    let text: String = (1..=200).map(|n| format!("line {n}\n")).collect();
    let mut h = Harness::new(&format!("|{text}"));
    h.keys("M-s l").type_text("line");
    let before = first(&h);
    assert_eq!(first(h.keys("C-n C-n")), before);
    assert_ne!(first(h.keys("C-v C-v C-v C-v")), before);
}

/// 画面のいちばん上の段。
fn first(h: &Harness) -> String {
    h.frame().windows.iter().find(|w| w.is_active).expect("window").rows[0].text.clone()
}

/// 選ぶ行の下端と、候補の並びの上端。
fn shown(h: &Harness) -> (f32, f32) {
    let frame = h.frame();
    let window = frame.windows.iter().find(|w| w.is_active).expect("window");
    let row = window.rows.iter().position(|r| r.spans.iter().any(|(_, face)| *face == Face::CurrentMatch));
    let list = frame.bottom_rect.y - popup(h).items.len() as f32 * SIZES.list_line;
    (row.map_or(f32::MAX, |n| window.body.y + window.edge + n as f32 + 1. - window.hidden), list)
}

/// 本文に見せるもののない問いは、候補を並べても、本文を動かさない。
#[test]
fn other_lists_do_not_move_the_text() {
    let text: String = (1..=200).map(|n| format!("line {n}\n")).collect();
    for keys in ["M-x", "C-x b", "C-x C-f"] {
        let mut h = Harness::new(&format!("|{text}"));
        h.keys("C-u 3 0 C-n");
        let before = first(&h);
        assert_eq!(first(h.keys(keys)), before, "{keys}");
        assert_eq!(first(h.keys("C-n C-g")), before, "{keys}");
    }
}
