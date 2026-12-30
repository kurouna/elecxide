//! 元: elecxzy `utils/queryReplace.test.ts`、`keybinds/replaceSession.test.ts`

use testkit::Harness;

fn ask(before: &str, start: &str, from: &str, to: &str) -> Harness {
    let mut h = Harness::new(before);
    h.keys(start).type_text(from).keys("Enter").type_text(to).keys("Enter");
    h
}

#[test]
fn answering_one_by_one() {
    let mut h = ask("|a a a a", "M-%", "a", "b");
    h.keys("y n y q");
    assert_eq!((h.text().as_str(), h.message()), ("b a b a", "Replaced 2 occurrences"));
    h.keys("C-/");
    assert_eq!(h.text(), "b a a a", "1 件ずつ戻せる");
}

/// `\B` や `\b` は前の文字を見る。残りをまとめて置き換えても、今の一致を落とさない。
#[test]
fn the_rest_sees_what_comes_before() {
    let mut h = Harness::new("|xfoo yfoo foo\n");
    h.execute("query-replace-regexp", &[r"\Bfoo", "bar"]);
    h.keys("!");
    assert_eq!(h.text(), "xbar ybar foo\n");
}

#[test]
fn the_rest_at_once() {
    let mut h = ask("|a a a", "M-%", "a", "bb");
    h.keys("n !");
    assert_eq!((h.text().as_str(), h.message()), ("a bb bb", "Replaced 2 occurrences"));
    h.keys("C-/");
    assert_eq!(h.text(), "a a a");
}

#[test]
fn last_one_and_unknown_answers() {
    let mut h = ask("|a a", "M-%", "a", "b");
    h.keys("x");
    assert_eq!((h.text().as_str(), h.message()), ("a a", "Type y, n, !, . or q"));
    h.keys(".");
    assert_eq!(h.text(), "b a");
    assert!(!h.editor.is_searching());
}

#[test]
fn a_replacement_containing_the_target_is_not_found_again() {
    let mut h = ask("|aa", "M-%", "a", "aa");
    h.keys("y y");
    assert!(!h.editor.is_searching());
    assert_eq!(h.text(), "aaaa");
}

#[test]
fn groups_are_expanded() {
    let mut h = ask("|k1=v1 k2=v2", "C-M-%", r"(\w+)=(\w+)", r"\2:\1[\&]\\");
    h.keys("!");
    assert_eq!(h.text(), r"v1:k1[k1=v1]\ v2:k2[k2=v2]\");
}

#[test]
fn a_bad_replacement_can_be_corrected() {
    let mut h = ask("|a", "C-M-%", "a", r"\1");
    assert!(h.editor.prompt().is_some());
    h.keys("Backspace Backspace").type_text("b").keys("Enter y");
    assert_eq!(h.text(), "b");
}

#[test]
fn empty_matches_move_on() {
    let mut h = ask("|a\nb", "C-M-%", "^", "> ");
    h.keys("y y");
    assert_eq!(h.text(), "> a\n> b");
    let mut h = ask("|a\nb", "C-M-%", "^", "> ");
    h.keys("!");
    assert_eq!(h.text(), "> a\n> b");
}

#[test]
fn replacing_without_asking() {
    let run = |before: &str, command: &str| {
        let mut h = Harness::new(before);
        h.command(command).type_text("a").keys("Enter").type_text("b").keys("Enter");
        (h.state(), h.message().to_owned())
    };
    assert_eq!(
        run("a |a a", "replace-string"),
        ("a |b b".into(), "Replaced 2 occurrences for \"a\".".into())
    );
    assert_eq!(run("a |a a", "replace-string-buffer").0, "b |b b");
    assert_eq!(run("a ¦a| a", "replace-string-region").0, "a b| a");
    assert_eq!(run("|c", "replace-string").1, "No matches found for \"a\" in the requested range.");
}

/// Emacs と同じく、クリックは置換を終えてから、いつもの動きをする。
#[test]
fn a_click_ends_the_replacement() {
    let mut h = Harness::new("|a a a\nb");
    h.keys("M-% a Enter x Enter y");
    let window = h.editor.windows().focus();
    let _ = h.send(editor::Input::Click { window, x: 0., y: 1., extend: false, clicks: 1 });
    assert_eq!(h.state(), "x a a\n|b");
    h.type_text("y");
    assert_eq!(h.text(), "x a a\nyb");
}
