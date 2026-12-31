//! 元: elecxzy `utils/completionPreviewUtils.test.ts`、`keybinds/EmacsCommands.dabbrev.test.ts`

use editor::{Input, Preedit};
use proptest::prelude::*;
use settings::Settings;
use style::Face;
use testkit::Harness;

fn with_preview(marked: &str) -> Harness {
    let mut h = Harness::new(marked);
    h.editor.configure(Settings { completion_preview: true, ..Settings::default() });
    h
}

/// 薄く出ている続き。
fn preview(h: &Harness) -> Option<String> {
    let rows = h.frame().windows.remove(0).rows;
    let shown = |r: &editor::Row| {
        let (at, _) = r.spans.iter().find(|(_, face)| *face == Face::Suggestion)?.clone();
        Some(r.text[at].to_owned())
    };
    rows.iter().find_map(shown)
}

/// `before` の後ろに `typed` を打ったときに出る続き。
fn typing(before: &str, typed: &str) -> Option<String> {
    let mut h = with_preview(before);
    h.type_text(typed);
    preview(&h)
}

#[test]
fn the_rest_of_a_nearby_word_is_shown() {
    let some = |s: &str| Some(s.to_owned());
    assert_eq!(typing("resultAccumulator re|", "s"), some("ultAccumulator"));
    assert_eq!(typing("resultAccumulator r|", "e"), None, "3 文字から");
    assert_eq!(typing("resultAccumulator re|X", "s"), None, "語の途中では出さない");
    assert_eq!(typing("alpha beta gamm|", "a"), None);
    assert_eq!(typing("foo fo|", "o"), None, "伸ばす余地が無い");
    assert_eq!(typing("xxfoobar fo|", "o"), None, "語の途中に埋まったものは候補にしない");
    assert_eq!(typing("日本語入力 日本|", "語"), some("入力"));
    assert_eq!(typing("alphaFar alphaNear al| alphaAfter", "p"), some("haNear"));
    assert_eq!(typing("al| alphaAfter alphaLater", "p"), some("haAfter"));
}

#[test]
fn it_shows_only_while_typing() {
    let mut h = with_preview("foobar f|");
    h.type_text("oo");
    assert_eq!(preview(&h).as_deref(), Some("bar"));
    assert_eq!(h.text(), "foobar foo", "本文は変わらない");
    let compose = |h: &mut Harness, text: &str| {
        let _ = h.send(Input::Preedit(Preedit { text: text.into(), ..Preedit::default() }));
    };
    compose(&mut h, "か");
    assert_eq!(preview(&h), None, "変換中は出さない");
    compose(&mut h, "");
    assert_eq!(preview(&h).as_deref(), Some("bar"));
    h.keys("M-x");
    assert_eq!(preview(&h), None);
    h.keys("C-g");
    assert_eq!(preview(&h), None, "やめたら消える");
    h.type_text("bx").keys("Backspace");
    assert_eq!(preview(&h).as_deref(), Some("ar"), "消した後にも出る");
    h.keys("C-b C-f");
    assert_eq!(preview(&h), None);
}

#[test]
fn tab_accepts_it_only_while_it_shows() {
    let mut h = with_preview("foobar fo|, x");
    h.type_text("o").keys("Tab");
    assert_eq!((h.state().as_str(), preview(&h)), ("foobar foobar|, x", None));
    h.keys("C-/");
    assert_eq!(h.state(), "foobar foo|, x", "undo は 1 回");
    h.keys("Tab");
    assert_eq!(h.state(), "foobar foo    |, x");

    let mut h = Harness::new("foobar fo|");
    h.type_text("o").keys("Tab");
    assert_eq!(h.text(), "foobar foo    ", "使う設定にしなければ出ない");
}

#[test]
fn completing_goes_through_the_words_nearby() {
    let mut h = Harness::new("alphaFar xalphaNo alphaNear al| alphaAfter alphaNear");
    for expected in ["alphaNear", "alphaFar", "alphaAfter"] {
        h.keys("M-/");
        assert_eq!(h.text(), format!("alphaFar xalphaNo alphaNear {expected} alphaAfter alphaNear"));
    }
    h.keys("M-/");
    assert_eq!(h.message(), "No further dynamic expansion found");
    let mut h = Harness::new("a.bcd +|");
    h.keys("M-/");
    assert_eq!(h.message(), "No dynamic expansion found");
}

proptest! {
    /// 見えている続きは、`M-/` の 1 番目と同じ。
    #[test]
    fn what_shows_is_what_completing_gives(
        words in prop::collection::vec("[ab]{1,6}|日本[語a]{0,3}|[.\n]", 0..30),
        after in prop::collection::vec("[ab]{1,6}|日本[語a]{0,3}", 0..10),
        typed in "[ab]{3,5}|日本語",
    ) {
        let marked = format!("{} | {}", words.join(" "), after.join(" "));
        let mut shown = with_preview(&marked);
        let mut asked = Harness::new(&marked);
        shown.type_text(&typed);
        asked.type_text(&typed);
        let has_preview = preview(&shown).is_some();
        shown.keys("Tab");
        asked.keys("M-/");
        if has_preview {
            prop_assert_eq!(shown.state(), asked.state());
        } else {
            prop_assert_eq!(asked.message(), "No dynamic expansion found");
        }
    }
}

/// 問いに打っている間は、本文の続きを探さない。
#[test]
fn nothing_is_suggested_while_asking() {
    let mut h = with_preview("resultAccumulator re|");
    h.type_text("s").keys("M-x").type_text("res").keys("C-g");
    assert_eq!(preview(&h), None);
}
