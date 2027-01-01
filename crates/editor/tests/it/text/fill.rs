//! 元: elecxzy `keybinds/EmacsCommands.commands.test.ts` (fill)、`utils/autoFill.test.ts`。
//! 折り方そのものは `transform` で確かめる。

use editor::{Effect, Input, Store};
use proptest::prelude::*;
use settings::Settings;
use testkit::Harness;

fn with_column(wrap_column: usize, auto_fill: bool, marked: &str) -> Harness {
    let mut h = Harness::with_settings(Settings { wrap_column, auto_fill, ..Settings::default() });
    h.open("t", marked);
    h
}

#[test]
fn the_paragraph_at_the_cursor_is_filled() {
    let mut h = with_column(7, false, "x x\n\naaa bbb c|cc\nddd\n\ny y");
    assert_eq!(h.keys("M-q").state(), "x x\n\naaa bbb\nc|cc ddd\n\ny y");
    assert_eq!(h.message(), "Filled paragraph");
    assert_eq!(h.keys("M-q").message(), "Already filled (wrap-column: 7)");
    assert_eq!(h.keys("M-Q").state(), "x x\n\naaa bbb c|cc ddd\n\ny y");
    assert_eq!(h.message(), "Unfilled paragraph");
    assert_eq!(h.keys("M-Q").message(), "Already unfilled (single line)");
    assert_eq!(h.keys("C-/").text(), "x x\n\naaa bbb\nccc ddd\n\ny y");
    assert_eq!(Harness::new("a\n|\nb").keys("M-q").message(), "No paragraph to fill");
}

#[test]
fn every_paragraph_of_the_region_is_filled() {
    let mut h = with_column(7, false, "¦aaa bbb ccc\n\nddd\neee|");
    h.keys("M-q");
    assert_eq!(h.text(), "aaa bbb\nccc\n\nddd eee");
    // 選んでいない C-Space の直後は、段落に働く
    let mut h = with_column(7, false, "aaa bbb ccc|");
    assert_eq!(h.keys("C-Space M-q").text(), "aaa bbb\nccc");
}

#[test]
fn one_sentence_per_line() {
    let mut h = with_column(70, false, "One. Two|.");
    assert_eq!(h.command("fill-paragraph-semlf").state(), "One.\nTwo|.");
}

#[test]
fn setting_the_wrap_column() {
    let mut h = with_column(70, false, "あい|うえ");
    assert_eq!(h.keys("C-u 4 0 C-x f").message(), "Wrap column set to 40 (was 70)");
    assert_eq!(h.keys("C-u C-x f").message(), "Wrap column set to 4 (was 40)");
    assert!(
        matches!(h.effects.last(), Some(Effect::Remember { store: Store::Settings, key: "wrapColumn", value }) if value == 4)
    );
    h.keys("C-x f 9 0 0 Enter");
    assert!(h.editor.prompt().is_some(), "直せるように開いたまま");
    h.keys("Backspace Enter");
    assert_eq!(h.message(), "Wrap column set to 90 (was 4)");
    assert_eq!(h.keys("C-u 0 C-x f").message(), "Wrap column must be at least 1");
}

#[test]
fn typing_past_the_column_breaks_the_line() {
    let mut h = with_column(8, true, "|");
    assert_eq!(h.type_text("aaa bbb ").state(), "aaa bbb |", "打った空白は残る");
    assert_eq!(h.type_text("ccc").state(), "aaa bbb\nccc|");
    let mut h = with_column(6, true, "|");
    assert_eq!(h.type_text("> aaa bbb").state(), "> aaa\n> bbb|");
    // 変換で確定した長い文字も、収まるまで折る
    let mut h = with_column(4, true, "|");
    let _ = h.send(Input::Text("あいうえお".into()));
    assert_eq!(h.state(), "あい\nうえ\nお|");
    assert_eq!(h.keys("C-/").text(), "", "折ったのも一緒に戻る");
    // 検索や M-x の入力は折らない
    let mut h = with_column(4, true, "|");
    h.keys("M-x").type_text("aaa bbb");
    assert_eq!(h.editor.prompt().map(|p| p.1), Some("aaa bbb".into()));
}

/// 桁にできないものでは、設定を変えない。
#[test]
fn a_column_out_of_range_is_refused() {
    for (marked, keys) in [("|あい", "C-u C-x f"), ("a|", "C-u 9 9 9 9 C-x f"), ("a|", "C-u - C-x f")] {
        let mut h = with_column(70, false, marked);
        h.keys(keys);
        assert_eq!(h.editor.settings().wrap_column, 70, "{keys}");
        assert!(h.message().starts_with("Wrap column must be"), "{keys}: {}", h.message());
    }
    // 行の初めから数える
    let mut h = with_column(70, false, "aaaa\nbb|");
    assert_eq!(h.keys("C-u C-x f").message(), "Wrap column set to 2 (was 70)");
}

proptest! {
    /// 何を打っても、空白と改行のほかは失われず、カーソルは打った所に付いて行き、打った行は桁に収まる。
    #[test]
    fn filling_while_typing_loses_nothing(
        column in 4usize..30,
        before in "[a-c]{1,6}( [a-cあ-う😀]{1,8}){0,6}",
        after in "([a-c]{1,4} ){0,2}",
        typed in "([a-dあ-え👨‍👩‍👧]{1,6} ?){1,6}",
    ) {
        let mut h = with_column(column, true, &format!("{before}|{after}"));
        h.type_text(&typed);
        let solid = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        let text = h.text();
        prop_assert_eq!(solid(&text), solid(&format!("{before}{typed}{after}")));
        let cursor = h.editor.view().cursor();
        prop_assert_eq!(solid(&text[..cursor]), solid(&format!("{before}{typed}")));
        for line in text[..cursor].lines().rev().skip(1) {
            // 空白の無い長い語は、はみ出してよい
            let is_one_word = !line.trim().contains(' ');
            prop_assert!(is_one_word || text::display_width(line.trim_end(), 4) <= column, "{line:?} > {column}");
        }
    }
}
