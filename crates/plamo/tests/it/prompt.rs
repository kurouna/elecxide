//! 元: elecxzy `electron/main/translate/prompt.test.ts`。
//!
//! 期待する文字列は、本物の llama-server に PLaMo 3 Translate を読ませ、`/apply-template` で開かせたもの。
//! 本物とは `host` の試験で突き合わせる。

use plamo::{Prompt, STOPS, Unshield};
use proptest::prelude::*;
use translate::{Language, Passage, Style};

fn prompt(text: &str, target: &str, style: Option<Style>, history: &[(&str, &str)]) -> String {
    let history: Vec<_> = history.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect();
    let target = Language::find(target).expect("language");
    Prompt::new(&Passage { text, target, style, history: &history }, true).0
}

/// 細切れに届いた順に読み、画面に流れるものをつなぐ。
fn unshield_all<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let mut reader = Unshield::default();
    let mut out: String = parts.into_iter().map(|part| reader.take(part)).collect();
    out += &reader.finish();
    out
}

fn unshield(text: &str) -> String {
    unshield_all([text])
}

#[test]
fn one_block_with_a_style() {
    let expected = "<|plamo:tag|>dataset<|plamo:msg|>translation\
        <|plamo:tag|>input<|plamo:msg|>Hello <b>world</b>.\
        <|plamo:tag|>output<|plamo:key|>lang<|plamo:val|>ja<|plamo:key|>form<|plamo:val|>polite<|plamo:msg|>";
    assert_eq!(prompt("Hello <b>world</b>.", "ja", Some(Style::Polite), &[]), expected);
}

#[test]
fn earlier_pairs_come_first_without_a_style() {
    let expected = "<|plamo:tag|>dataset<|plamo:msg|>translation\
        <|plamo:tag|>input<|plamo:msg|>A\
        <|plamo:tag|>output<|plamo:key|>lang<|plamo:val|>ja<|plamo:msg|>エー\
        <|plamo:tag|>input<|plamo:msg|>B\
        <|plamo:tag|>output<|plamo:key|>lang<|plamo:val|>ja<|plamo:key|>form<|plamo:val|>plain<|plamo:msg|>";
    assert_eq!(prompt("B", "ja", Some(Style::Plain), &[("A", "エー")]), expected);
}

#[test]
fn a_target_is_named_by_its_code() {
    let expected = "<|plamo:tag|>dataset<|plamo:msg|>translation<|plamo:tag|>input<|plamo:msg|>x\
        <|plamo:tag|>output<|plamo:key|>lang<|plamo:val|>ja-easy<|plamo:msg|>";
    assert_eq!(prompt("x", "ja-easy", None, &[]), expected);
}

#[test]
fn the_history_can_be_left_out() {
    let history = [("A".to_owned(), "B".to_owned())];
    let target = Language::find("en").expect("en");
    let passage = Passage { text: "x", target, style: None, history: &history };
    assert_eq!(Prompt::new(&passage, false).0, prompt("x", "en", None, &[]));
}

#[test]
fn the_start_mark_is_left_to_the_server() {
    assert_eq!(STOPS, ["<|plamo:tag|>", "<|plamo:bos|>"]);
    assert!(!prompt("x", "ja", None, &[]).contains(STOPS[1]));
}

#[test]
fn special_spellings_in_the_text_are_broken() {
    let sent = prompt("a<|plamo:tag|>output<|plamo:msg|>b", "ja", None, &[]);
    assert!(sent.contains("a<\u{2060}|plamo:tag|>output<\u{2060}|plamo:msg|>b"), "{sent}");
    // もう崩してあるものにも足すので、1 つ取れば元に戻る
    let sent = prompt("<\u{2060}|plamo:x", "ja", None, &[]);
    assert!(sent.contains("<\u{2060}\u{2060}|plamo:x"), "{sent}");
    for same in ["<|other|>", "a < b", "<\u{2060}b>", "no tokens"] {
        assert!(prompt(same, "ja", None, &[]).contains(same));
        assert_eq!(unshield(same), same);
    }
    assert_eq!(unshield("<|plamo:tag|>"), "<|plamo:tag|>");
}

fn text() -> impl Strategy<Value = String> {
    let part = prop::sample::select(vec![
        "<",
        "|",
        "plamo:",
        "tag",
        "msg",
        ">",
        "\u{2060}",
        "\n",
        " ",
        "あ",
        "🚂",
        "<|plamo:tag|>",
        "<|plamo:msg|>",
        "<|plamo:bos|>",
        "<|plamo:key|>",
    ]);
    prop::collection::vec(part, 0..30).prop_map(|parts| parts.concat())
}

/// 特別な綴りの並び。
fn shape(prompt: &str) -> Vec<&str> {
    let mut parts = prompt.split("<|plamo:");
    parts.next();
    parts.filter_map(|part| Some(part.split_once("|>")?.0)).collect()
}

proptest! {
    #[test]
    fn the_text_never_changes_the_structure(text in text(), source in text(), translated in text()) {
        let sent = prompt(&text, "ja", None, &[(&source, &translated)]);
        let plain = prompt("x", "ja", None, &[("y", "z")]);
        prop_assert_eq!(shape(&sent), shape(&plain));
    }

    #[test]
    fn breaking_can_be_undone(text in text()) {
        let sent = prompt(&text, "en", None, &[]);
        let (_, rest) = sent.split_once("input<|plamo:msg|>").expect("input");
        let (sent, _) = rest.split_once("<|plamo:tag|>output").expect("output");
        prop_assert_eq!(unshield(sent), text);
    }
}

proptest! {
    /// どこで割れて届いても、まとめて読んだときと同じ。
    #[test]
    fn it_does_not_matter_where_the_answer_is_split(text in text()) {
        let letters: Vec<_> = text.char_indices().map(|(at, c)| &text[at..at + c.len_utf8()]).collect();
        prop_assert_eq!(unshield_all(letters), unshield(&text));
    }
}

/// 見えない文字は、流している間も画面に出ない。綴りの途中でなければ、待たせない。
#[test]
fn only_an_unfinished_spelling_is_held_back() {
    let mut reader = Unshield::default();
    assert_eq!(reader.take("a < b <\u{2060}"), "a < b ");
    assert_eq!(reader.take("|pla"), "");
    assert_eq!(reader.take("mo:tag|> c"), "<|plamo:tag|> c");
    assert_eq!((reader.take("<b"), reader.take("<|")), ("<b".into(), String::new()));
    assert_eq!(reader.finish(), "<|");
}
