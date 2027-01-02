//! 元: elecxzy `utils/mozc/{reconvert,replaceTarget,context}.test.ts`

use editor::{Bottom, Effect, Input, Preedit};
use proptest::prelude::*;
use testkit::Harness;

fn asked(h: &Harness) -> Option<(&str, &str)> {
    h.effects.iter().rev().find_map(|e| match e {
        Effect::Reconvert(text) => Some(("again", text.as_str())),
        Effect::UndoCommit(text) => Some(("undo", text.as_str())),
        _ => None,
    })
}

fn compose(h: &mut Harness, text: &str) {
    let _ = h.send(Input::Preedit(Preedit { text: text.into(), ..Preedit::default() }));
}

fn commit(h: &mut Harness, text: &str) {
    let _ = h.send(Input::Text(text.into()));
    compose(h, "");
}

/// 画面に見える 1 行目。
fn shown(h: &Harness) -> String {
    h.frame().windows[0].rows[0].text.clone()
}

#[test]
fn the_region_is_shown_as_it_converts() {
    let mut h = Harness::new("これは¦漢字|です");
    h.command("mozc-reconvert");
    assert_eq!(asked(&h), Some(("again", "漢字")));
    compose(&mut h, "漢字");
    assert_eq!((h.state().as_str(), shown(&h).as_str()), ("これは|漢字です", "これは漢字です"));
    compose(&mut h, "カンジ");
    assert_eq!((h.text().as_str(), shown(&h).as_str()), ("これは漢字です", "これはカンジです"));
    commit(&mut h, "感じ");
    assert_eq!((h.state().as_str(), shown(&h).as_str()), ("これは感じ|です", "これは感じです"));
    h.keys("C-/");
    assert_eq!(h.text(), "これは漢字です", "1 回の undo で戻る");
}

#[test]
fn giving_up_leaves_the_text_untouched() {
    let mut h = Harness::new("a¦漢字|b");
    h.command("mozc-reconvert");
    compose(&mut h, "感じ");
    compose(&mut h, "");
    assert_eq!((h.state().as_str(), h.editor.buffer().is_modified()), ("a漢字|b", false));
    h.type_text("x");
    assert_eq!(h.text(), "a漢字xb", "次に打つものは、置き換えない");
}

#[test]
fn choosing_the_same_text_is_not_an_edit() {
    let mut h = Harness::new("a¦漢字|b");
    h.command("mozc-reconvert");
    compose(&mut h, "漢字");
    commit(&mut h, "漢字");
    assert_eq!((h.state().as_str(), h.editor.buffer().is_modified()), ("a漢字|b", false));
}

#[test]
fn an_engine_that_cannot_leaves_the_region() {
    let mut h = Harness::new("a¦漢字|b");
    h.command("mozc-reconvert");
    compose(&mut h, "");
    h.type_text("x");
    assert_eq!(h.text(), "axb", "選んだままなので、打てば置き換わる");
}

#[test]
fn what_cannot_be_converted_again() {
    let long = format!("¦{}|", "字".repeat(257));
    for (text, why) in [
        ("漢字|", "Select the text"),
        ("¦漢\n字|", "within a line"),
        ("¦漢\t字|", "without tabs"),
        (long.as_str(), "Only 256 characters"),
    ] {
        let mut h = Harness::new(text);
        h.command("mozc-reconvert");
        assert!(asked(&h).is_none() && h.message().contains(why), "{text:?} {}", h.message());
    }
    let mut h = Harness::new("¦漢字|");
    h.keys("C-x C-q").command("mozc-reconvert");
    assert!(asked(&h).is_none());
}

#[test]
fn the_convert_key_toggles_without_a_region() {
    let mut h = Harness::new("a|");
    h.keys("Convert");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::ToggleInputMethod)) && asked(&h).is_none());
    let mut h = Harness::new("¦漢字|");
    h.keys("Convert");
    assert_eq!(asked(&h), Some(("again", "漢字")));
}

#[test]
fn a_commit_can_be_taken_back_at_once() {
    let mut h = Harness::new("a b|");
    compose(&mut h, "かんじ");
    commit(&mut h, "感じ");
    h.keys("C-Backspace");
    assert_eq!((asked(&h), h.text().as_str()), (Some(("undo", "感じ")), "a b感じ"));
    compose(&mut h, "感じ");
    commit(&mut h, "漢字");
    assert_eq!(h.state(), "a b漢字|");
    h.keys("C-Backspace");
    assert_eq!(asked(&h), Some(("undo", "漢字")), "取り消して確定したものも、また取り消せる");
}

/// 変換中の文字は、1 行の中に出す。改行を含むものを戻すと、行の並びが狂う。
#[test]
fn a_commit_with_a_line_break_stays_committed() {
    let mut h = Harness::new("a|");
    compose(&mut h, "x");
    commit(&mut h, "b\nc");
    h.keys("C-Backspace");
    assert_eq!((asked(&h), h.text().as_str()), (None, "ab\n"));
}

#[test]
fn otherwise_the_key_kills_a_word() {
    let taken_back = |before: &str, keys: &str| {
        let mut h = Harness::new(before);
        compose(&mut h, "か");
        commit(&mut h, "可");
        h.keys(&format!("{keys} C-Backspace"));
        asked(&h).is_some()
    };
    assert!(taken_back("one |", ""));
    for keys in ["x", "C-b C-f x", "C-b", "C-u 1", "C-/"] {
        assert!(!taken_back("one |", keys), "{keys}");
    }
    let mut h = Harness::new("one two three|");
    h.keys("C-Backspace C-Backspace");
    assert_eq!(h.text(), "one ");
    h.keys("C-y");
    assert_eq!(h.text(), "one two three", "続けたものは 1 つのキルになる");
}

#[test]
fn a_commit_in_the_minibuffer_is_not_the_texts() {
    let mut h = Harness::new("a|");
    h.keys("C-x C-f");
    compose(&mut h, "か");
    commit(&mut h, "可");
    h.keys("C-Backspace");
    assert!(asked(&h).is_none() && matches!(h.frame().bottom, Bottom::Prompt { .. }));
}

/// 対話するシェルなどに送った所は、もう書き換えられない。
#[test]
fn a_commit_that_was_sent_stays() {
    let mut h = Harness::new("|");
    h.command("shell");
    let request = h.effects.iter().find_map(|e| match e {
        Effect::Start(request, editor::Task::Shell { .. }) => Some(*request),
        _ => None,
    });
    compose(&mut h, "か");
    commit(&mut h, "可");
    // 打った所の後ろに出力が入ると、そこまでが送ったものになる
    let request = request.expect("shell");
    h.keys("Enter");
    h.answer_to(request, editor::Reply::Said("out\n".into()), false);
    h.keys("C-Backspace");
    assert_eq!(asked(&h), None);

    // 本文が変わらないまま、書き換えられなくなっても同じ
    let mut h = Harness::new("|");
    compose(&mut h, "か");
    commit(&mut h, "可");
    let id = h.editor.view().buffer;
    h.editor.protect(id, 0.."可".len());
    h.keys("C-Backspace");
    assert_eq!(asked(&h), None);
}

#[test]
fn the_context_is_what_is_before_the_cursor() {
    let context = |marked: &str| Harness::new(marked).editor.conversion_context();
    assert_eq!(context("前の行\n今日は|晴れ").as_deref(), Some("今日は"));
    assert_eq!(context("a\t東京|").as_deref(), Some("東京"));
    assert_eq!(context("a\n|b"), None);
    let long = context(&format!("{}終|", "字".repeat(1000))).expect("context");
    assert_eq!((long.chars().count(), long.ends_with('終')), (256, true));
    let mut h = Harness::new("東京|");
    h.keys("C-s");
    assert_eq!(h.editor.conversion_context(), None);
}

/// 変換し直している間に、裏の編集や別のコマンドで、隠している文字やカーソルが動くことがある。
#[test]
fn the_place_may_change_while_it_converts() {
    for (keys, shown, left) in [
        ("C-x C-f", "a漢字b", "a|漢字b"),
        ("C-e", "a漢字bカンジ", "a漢字b感じ|"),
        ("C-x b Enter", "カンジ", "感じ|"),
        ("C-a C-k", "カンジ", "感じ|"),
        ("C-f Enter", "a漢", "a漢\n感じ|字b"),
    ] {
        let mut h = Harness::new("a¦漢字|b");
        h.command("mozc-reconvert");
        compose(&mut h, "カンジ");
        h.keys(keys);
        assert_eq!(h.frame().windows[0].rows[0].text, shown, "{keys}");
        commit(&mut h, "感じ");
        assert_eq!(h.state(), left, "{keys}: 隠していた文字は消さない");
    }
}

#[test]
fn a_refused_commit_cannot_be_taken_back() {
    let mut h = Harness::new("可|");
    h.keys("C-x C-q");
    compose(&mut h, "か");
    commit(&mut h, "可");
    h.keys("C-Backspace");
    assert!(asked(&h).is_none() && h.text() == "可");
}

proptest! {
    /// 変換中は、選んだ所だけが変換中の文字に替わって見え、本文は変わらない。折り返していても同じ。
    #[test]
    fn only_the_region_looks_different(
        parts in ["[a漢\u{301}]{0,90}", "[a漢]{1,9}", "[a漢]{0,90}"],
        with in "[xかな]{1,30}",
    ) {
        let [before, region, after] = parts;
        let mut h = Harness::new(&format!("{before}¦{region}|{after}"));
        h.command("mozc-reconvert");
        compose(&mut h, &with);
        let rows: String = h.frame().windows[0].rows.iter().map(|r| r.text.as_str()).collect();
        prop_assert_eq!(rows, format!("{before}{with}{after}"));
        prop_assert_eq!(h.text(), format!("{before}{region}{after}"));
        commit(&mut h, &with);
        prop_assert_eq!(h.state(), format!("{before}{with}|{after}"));
    }
}

/// 変換が始まる前に問いが開いても、本文の位置で、問いのカーソルを動かさない。
#[test]
fn a_question_is_not_moved_by_the_conversion_of_the_text() {
    let mut h = Harness::new("a¦漢字|b");
    h.command("mozc-reconvert");
    h.keys("M-x").type_text("goto-line");
    let cursor = |h: &Harness| {
        let Bottom::Prompt { cursor, .. } = h.frame().bottom else { panic!("no prompt") };
        cursor
    };
    let before = cursor(&h);
    compose(&mut h, "感");
    assert_eq!(cursor(&h), before + "感".len(), "変換中の文字の後ろ");
    compose(&mut h, "");
    assert_eq!(cursor(&h), before);
}

/// 変換中に問いが開いたら、本文の変換はやめたことになる。本文のカーソルも、元の文字の後ろに戻る。
#[test]
fn a_question_ends_the_conversion_of_the_text() {
    let mut h = Harness::new("a¦漢字|b");
    h.command("mozc-reconvert");
    compose(&mut h, "感");
    h.keys("M-x");
    compose(&mut h, "");
    h.keys("C-g");
    assert_eq!(h.state(), "a漢字|b");
}
