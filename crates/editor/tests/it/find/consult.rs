//! 元: elecxzy `utils/consultLineUtils.test.ts`、`keybinds/ConsultLineCommands.test.ts`

use constants::listing::CONSULT_MAX_LINES;
use editor::{Bottom, Popup};
use style::Face;
use testkit::Harness;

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
