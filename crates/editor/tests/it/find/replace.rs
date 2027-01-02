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

/// 長い文字を尋ねても、答え方は切れずに見える。
#[test]
fn what_to_press_is_always_shown() {
    let long = "あ".repeat(200);
    let mut h = Harness::new(&format!("|{long}"));
    h.execute("query-replace", &[&long, &"b\n".repeat(100)]);
    let editor::Bottom::Echo(label) = h.frame().bottom else { panic!("no question") };
    assert!(label.ends_with("(y, n, !, ., q) ") && label.chars().count() < 120, "{label}");
    assert!(!label.contains('\n'));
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
fn the_last_one() {
    let mut h = ask("|a a", "M-%", "a", "b");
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
        ("a b b|".into(), "Replaced 2 occurrences for \"a\".".into())
    );
    assert_eq!(run("a |a a", "replace-string-buffer").0, "b b b|");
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

/// Emacs と同じく、答えでないキーは、置換を終えてからいつもどおり働く。
#[test]
fn any_other_key_ends_it_and_does_its_work() {
    let start = || {
        let mut h = ask("|a a a", "M-%", "a", "b");
        h.keys("y");
        assert!(h.editor.is_searching());
        assert_eq!(h.state(), "b a| a");
        h
    };
    for (keys, state) in [
        ("C-f", "b a |a"),
        ("x", "b ax| a"),
        ("ArrowLeft", "b |a a"),
        ("C-x C-x", "|b a a"),
        ("M-x", "b a| a"),
        ("C-c C-c C-c", "b a| a"),
        ("Z", "b aZ| a"),
    ] {
        let mut h = start();
        h.keys(keys);
        assert!(!h.editor.is_searching(), "{keys}");
        h.editor.prompt().is_some().then(|| h.keys("C-g"));
        assert_eq!(h.state().replace('¦', ""), state, "{keys} {}", h.message());
    }
    let mut h = start();
    h.keys("C-SPC".replace("SPC", "Space").as_str());
    assert!(!h.editor.is_searching());
    // 日本語の入力も、終えてから入る
    let mut h = start();
    let _ = h.send(editor::Input::Text("漢字".into()));
    assert_eq!(h.state(), "b a漢字| a");
}

/// 元: elecxzy `Buffer.replaceRange`。まとめて置き換えると、カーソルは範囲の終わりへ動く。
#[test]
fn the_cursor_goes_to_the_end_of_what_was_replaced() {
    for (before, command, after) in [
        ("a |a a\nz", "replace-string-buffer", "bb bb bb\nz|"),
        ("|a a\nz", "replace-string-buffer", "bb bb\nz|"),
        ("a a\nz|", "replace-string-buffer", "bb bb\nz|"),
        ("a |a a\nz", "replace-string", "a bb bb\nz|"),
        ("¦a a |a\nz", "replace-string-region", "bb bb |a\nz"),
        ("|a a ¦a\nz", "replace-string-region", "bb bb |a\nz"),
    ] {
        let mut h = Harness::new(before);
        h.execute(command, &["a", "bb"]);
        assert_eq!(h.state(), after, "{command} {before}");
        h.keys("C-/");
        assert_eq!(h.text(), Harness::new(before).text(), "1 回で戻る");
    }
    let mut h = Harness::new("x |a z");
    h.execute("replace-string-buffer", &["a", "bb"]);
    h.keys("C-u C-Space");
    assert_eq!(h.state(), "x |bb z", "元の位置へ戻れる");
    // 一致が無ければ動かない
    let mut h = Harness::new("x |a z");
    h.execute("replace-string-buffer", &["q", "bb"]);
    assert_eq!(h.state(), "x |a z");
}

/// 長さの無い一致や、行の端での一致でも、`!` は 1 つずつ `y` と答えたのと同じになり、1 回の undo で戻る。
#[test]
fn the_rest_equals_answering_yes_to_each() {
    for (before, from, to, after) in [
        ("|a\n\nb", "^", "> ", "> a\n> \n> b"),
        ("|a\n\nb", "$", ";", "a;\n;\nb;"),
        ("|a\n\nb\n", "$", ";", "a;\n;\nb;\n;"),
        ("|baac", "a*", "-", "-b-c-"),
        ("|aab", "a*", "x", "xbx"),
        ("|日a本", "a*", "-", "-日-本-"),
        // 一致は文字ごとに探すので、合わせて 1 つに見える文字の間にも、長さの無い一致がある
        ("|e\u{301}b", "a*", "-", "-e-\u{301}-b-"),
        ("|aa aa", "^a", "", "a aa"),
        // 前の一致を消しても、次の一致が何だったかは変わらない
        ("|ab ab", r"a|\Bb", "", " "),
        ("|ab", r"(a)|\B(b)", r"\2\1", "ab"),
        ("|a a\na", "a$", "b", "a b\nb"),
        ("|", "^", "x", "x"),
    ] {
        let start = before.replace('|', "");
        let ask = || {
            let mut h = Harness::new(before);
            h.execute("query-replace-regexp", &[from, to]);
            h
        };
        let mut one_by_one = ask();
        for _ in 0..20 {
            if one_by_one.editor.is_searching() {
                one_by_one.keys("y");
            }
        }
        assert_eq!(one_by_one.text(), after, "{before:?} {from} を 1 つずつ");
        let mut at_once = ask();
        at_once.keys("!");
        assert_eq!(at_once.text(), after, "{before:?} {from} を一度に");
        assert_eq!(at_once.message(), one_by_one.message(), "{before:?} {from}");
        at_once.keys("C-/");
        assert_eq!(at_once.text(), start, "{before:?} {from}");
        at_once.keys("M-_");
        assert_eq!(at_once.text(), after, "{before:?} {from}");
    }
}

/// 記号は、正規表現でなければ、そのまま入る。
#[test]
fn marks_mean_nothing_without_a_regexp() {
    let mut h = Harness::new("|a.b axb");
    h.execute("replace-string", &["a.b", r"$1\1\&"]);
    assert_eq!(h.text(), r"$1\1\& axb");
}

/// 尋ねている間に外から書き換わっても、残りを正しく置き換える。
#[test]
fn a_change_from_outside_moves_what_is_left() {
    let mut h = Harness::new("x\n|a a a");
    h.execute("query-replace", &["a", "b"]).keys("n");
    h.write("test.txt", "long\nlines\na a a");
    let _ = h.send(editor::Input::Host(editor::HostEvent::Touched));
    assert_eq!(h.text(), "long\nlines\na a a", "取り込んでいる");
    h.keys("! C-g");
    assert_eq!(h.text(), "long\nlines\na b b");
}

/// 置き換えた後なら、外の変更を取り込まず、問いも続く。
#[test]
fn a_change_from_outside_after_a_replacement_is_not_taken_in() {
    let mut h = Harness::new("|a a a");
    h.execute("query-replace", &["a", "b"]).keys("y");
    h.write("test.txt", "a zz a");
    let _ = h.send(editor::Input::Host(editor::HostEvent::Touched));
    h.keys("! C-g");
    assert_eq!(h.text(), "b b b");
    assert_eq!(h.disk("test.txt"), "a zz a");
}

/// 2 つの問いに答えさせてから、できないと言わない。
#[test]
fn nothing_is_asked_without_a_region() {
    let mut h = Harness::new("|a b\na b");
    h.command("replace-string-region");
    assert!(h.editor.prompt().is_none());
    assert_eq!(h.message(), "The mark is not set now, or the region is empty.");
    h.keys("C-x Space C-n C-f").command("replace-string-region");
    assert!(h.editor.prompt().is_none());
    assert_eq!(h.message(), "A rectangle is selected; select ordinary text to replace in it");
}
