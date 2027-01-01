//! 元: elecxzy `utils/{searchUtils,isearchOrigin,isearchPrompt}.test.ts`

use editor::Row;
use settings::Settings;
use style::Face;
use testkit::Harness;

/// 端を回ったことは、打った字を消しても忘れない。全部消せば忘れる。
#[test]
fn coming_round_is_remembered_while_typing() {
    let mut h = Harness::new("foo fox |");
    h.keys("C-s f o C-s");
    let is_wrapped = |h: &Harness| format!("{:?}", h.frame().bottom).contains("Wrapped");
    assert!(is_wrapped(&h), "{:?}", h.frame().bottom);
    assert!(is_wrapped(h.keys("o")) && is_wrapped(h.keys("Backspace")));
    assert!(!is_wrapped(h.keys("Backspace Backspace")));
}

/// 1 つに見える字は、1 回で消える。
#[test]
fn erasing_takes_a_whole_cluster() {
    let mut h = Harness::new("|x👍 x👍🏽");
    h.keys("C-s x");
    let _ = h.send(editor::Input::Text("👍🏽".into()));
    assert_eq!(h.state(), "x👍 x👍🏽|");
    assert_eq!(h.keys("Backspace").state(), "x|👍 x👍🏽", "色だけを消して `x👍` を探すことはない");
}

/// 字を消すと、前へ進んで着いた一致へ戻る。始めた所まで戻ると、進んだ分をやり直すことになる。
#[test]
fn erasing_returns_to_the_match_that_was_reached() {
    let mut h = Harness::new("|ab ab ab abx");
    h.keys("C-s a b C-s");
    assert_eq!(h.state(), "ab ab| ab abx");
    h.keys("x");
    assert_eq!(h.state(), "ab ab ab abx|");
    assert_eq!(h.keys("Backspace").state(), "ab ab| ab abx");
    assert_eq!(h.keys("z Backspace").state(), "ab ab| ab abx");
    // 全部消せば、始めた所から
    assert_eq!(h.keys("Backspace Backspace a").state(), "a|b ab ab abx");
}

#[test]
fn narrowing_as_you_type() {
    let mut h = Harness::new("|a ab abc");
    h.keys("C-s a");
    assert_eq!(h.state(), "a| ab abc");
    h.type_text("b");
    assert_eq!(h.state(), "a ab| abc");
    h.type_text("c");
    assert_eq!(h.state(), "a ab abc|");
    h.keys("Backspace");
    assert_eq!(h.state(), "a ab| abc");
    h.keys("Backspace Backspace");
    assert_eq!(h.state(), "|a ab abc");
}

#[test]
fn repeating_wraps_around() {
    let mut h = Harness::new("x |x x");
    h.keys("C-s x C-s");
    assert_eq!(h.state(), "x x x|");
    h.keys("C-s");
    assert!(echo(&h).starts_with("Failing I-search: "));
    h.keys("C-s");
    assert_eq!(h.state(), "x| x x");
    assert!(echo(&h).starts_with("Wrapped I-search: "));
}

fn echo(h: &Harness) -> String {
    match h.frame().bottom {
        editor::Bottom::Echo(e) => e,
        other => panic!("{other:?}"),
    }
}

#[test]
fn searching_backward() {
    let mut h = Harness::new("ab ab ab|");
    h.keys("C-r a b");
    assert_eq!(h.state(), "ab ab |ab");
    h.keys("C-r");
    assert_eq!(h.state(), "ab |ab ab");
    h.keys("C-s");
    assert_eq!(h.state(), "ab ab ab|", "向きを変えると、今の一致の次へ進む");
}

#[test]
fn quitting_goes_back_and_moving_stays() {
    let mut h = Harness::new("|a b");
    h.keys("C-s b C-g");
    assert_eq!((h.state().as_str(), h.message()), ("|a b", "Quit"));
    h.keys("C-s b C-a");
    assert_eq!(h.state(), "|a b");
    assert!(!h.editor.is_searching());
    h.keys("C-e C-u C-Space");
    assert_eq!(h.state(), "|a b", "始めた所がマークに残る");
}

#[test]
fn letter_case_matters_only_with_capitals() {
    let mut h = Harness::new("|abc ABC");
    h.keys("C-s").type_text("AB");
    assert_eq!(h.state(), "abc AB|C");
}

#[test]
fn the_last_string_is_reused() {
    let mut h = Harness::new("|x x x");
    h.keys("C-s x Enter C-s C-s");
    assert_eq!(h.state(), "x x| x");
}

#[test]
fn growing_with_the_next_word() {
    let mut h = Harness::new("|foo bar foo bar");
    h.keys("C-s f C-w C-s");
    assert_eq!(h.state(), "foo bar foo| bar");
    // 後ろ向きでは、カーソルは一致の始まりにある
    let mut h = Harness::new("foo bar|");
    h.keys("C-r f o C-w");
    assert!(echo(&h).ends_with(": foo"), "{}", echo(&h));
    h.keys("C-w");
    assert!(echo(&h).ends_with(": foo bar"), "{}", echo(&h));
    assert_eq!(h.state(), "|foo bar");
}

#[test]
fn regexps() {
    let mut h = Harness::new("|a1 b22");
    h.keys("C-M-s").type_text(r"\d\d");
    assert_eq!(h.state(), "a1 b22|");
    let mut h = Harness::new("|a");
    h.keys("C-M-s").type_text("(");
    assert!(echo(&h).contains('['), "{}", echo(&h));
}

#[test]
fn matches_are_coloured() {
    let mut h = Harness::new("|x x");
    h.keys("C-s x");
    let spans = &h.frame().windows[0].rows[0].spans;
    assert_eq!(spans.iter().filter(|(_, f)| *f == Face::Match).count(), 2);
    assert_eq!(spans.iter().filter(|(_, f)| *f == Face::CurrentMatch).count(), 1);
}

#[test]
fn japanese_comes_from_the_input_method() {
    let mut h = Harness::new("|今日は日本語");
    h.keys("C-s");
    let _ = h.send(editor::Input::Text("日本".into()));
    assert_eq!(h.state(), "今日は日本|語");
}

/// 折り返しは見た目だけのもの。一致は、折り返しをまたいでも 1 つで、段の端は行の端ではない。
#[test]
fn matches_do_not_know_about_wrapping() {
    let mut h = Harness::with_settings(Settings { line_wrapping: true, ..Settings::default() });
    let coloured = |h: &Harness| {
        let rows = h.frame().windows.swap_remove(0).rows;
        let is_match = |f: &Face| matches!(f, Face::Match | Face::CurrentMatch);
        let of = |row: &Row| -> usize {
            let on = |i: usize| row.spans.iter().any(|(at, f)| is_match(f) && at.contains(&i));
            (0..row.text.len()).filter(|i| on(*i)).count()
        };
        rows.iter().map(of).collect::<Vec<_>>()
    };
    // 語の途中で、2 度折り返す長さ
    let columns = 200;
    h.open("a.txt", &format!("|x {}", "z".repeat(columns)));
    h.keys("C-s").type_text(&"z".repeat(columns));
    let whole: usize = coloured(&h).iter().sum();
    assert_eq!(whole, columns);
    h.keys("C-g C-M-s").type_text("^.");
    assert_eq!(coloured(&h).iter().sum::<usize>(), 1, "行の頭は 1 つだけ");
}

#[test]
fn turning_back_after_the_last_match_goes_to_that_match() {
    let mut h = Harness::new("x x| x x");
    h.keys("C-s x C-s C-s");
    assert!(echo(&h).starts_with("Failing"), "{}", echo(&h));
    h.keys("C-r");
    assert_eq!(h.state(), "x x x |x");
    let mut h = Harness::new("x x |x x");
    h.keys("C-r x C-r C-r C-r");
    assert!(echo(&h).starts_with("Failing"), "{}", echo(&h));
    h.keys("C-s");
    assert_eq!(h.state(), "x| x x x");
}

/// 式が伸びて手前にも合うようになったら、始めた所から見て近い方へ移る。
#[test]
fn a_longer_regexp_may_match_earlier() {
    let mut h = Harness::new("|x cd ab cd ab");
    h.keys("C-M-s a b");
    assert_eq!(h.state(), "x cd ab| cd ab");
    h.type_text("|cd");
    assert_eq!(h.state(), "x cd| ab cd ab");
    h.keys("C-s");
    assert_eq!(h.state(), "x cd ab| cd ab");
    h.keys("C-s").type_text("?");
    assert_eq!(h.state(), "x cd ab cd| ab", "進んだ所より手前へは戻らない");
}

#[test]
fn a_regexp_is_searched_backward() {
    let mut h = Harness::new("a1 b22 c333|");
    h.keys("C-M-r").type_text("[0-9]+");
    h.keys("Enter");
    assert!(h.state().starts_with("a1 b22 c33|3"), "{}", h.state());
    h.command("beginning-of-buffer").keys("C-M-r").type_text("b2+");
    assert!(h.message().is_empty() || h.state().starts_with('|'), "前には無い: {}", h.state());
}

/// 本文やキルリングから足したものは、正規表現でも、その文字のまま探す。
#[test]
fn what_is_yanked_into_a_regexp_is_taken_literally() {
    let mut h = Harness::new("¦a.b(| axb( a.b(");
    h.keys("M-w C-a");
    h.keys("C-M-s C-y");
    assert_eq!(echo(&h), r"Regexp I-search: a\.b\(", "{}", h.state());
    h.keys("C-s");
    assert!(h.state().starts_with("a.b( axb( "), "{}", h.state());
    assert_eq!(h.state(), "a.b( axb( a.b(|");
}
