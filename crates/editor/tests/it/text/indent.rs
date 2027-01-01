//! 元: elecxzy `utils/electricIndent.test.ts`、`hooks/useIndent.dom.test.ts`、`hooks/useShift.dom.test.ts`。
//! 揃え方そのものは `transform` で確かめる。

use editor::Bottom;
use settings::Settings;
use testkit::{Harness, check};

fn file(name: &str, marked: &str) -> Harness {
    let mut h = Harness::with_settings(Settings { electric_indent: true, ..Settings::default() });
    h.open(name, marked);
    h
}

#[test]
fn the_region_is_indented_and_stays_selected() {
    let mut h = file("a.rs", "{\n¦a\n  {\nb|\n}\n}\n");
    assert_eq!(h.keys("C-M-\\").state(), "{\n¦    a\n    {\n        b|\n}\n}\n");
    assert_eq!(h.keys("C-/").text(), "{\na\n  {\nb\n}\n}\n");
    // 選んでいなければ、カーソルのある行だけ。カーソルは元の文字に付いて動く
    let mut h = file("a.rs", "{\na|b\nc\n");
    assert_eq!(h.keys("C-M-\\").state(), "{\n    a|b\nc\n");
}

#[test]
fn the_whole_buffer_is_indented() {
    let mut h = file("a.json", "{\n\"a\": [\n1|\n]\n}");
    assert_eq!(h.command("indent-buffer").state(), "{\n    \"a\": [\n        1|\n    ]\n}");
    assert_eq!(h.message(), "Indented buffer");
    assert_eq!(h.command("indent-buffer").message(), "Buffer is already indented");
}

/// 字下げに意味のある言語を揃え直すと壊れる。
#[test]
fn languages_without_brackets_are_left_alone() {
    for name in ["a.py", "a.yaml", "Makefile", "a.txt"] {
        let mut h = file(name, "if a:\n    b|\n");
        h.command("indent-buffer");
        assert_eq!(h.text(), "if a:\n    b\n");
        assert!(h.message().starts_with("Indentation is not supported for this mode: "), "{}", h.message());
    }
}

#[test]
fn enter_follows_the_blocks_of_the_language() {
    let enter = |name: &str, marked: &str| file(name, marked).keys("Enter").state();
    assert_eq!(enter("a.py", "  if a:|"), "  if a:\n      |");
    assert_eq!(enter("a.py", "x = 'a:'|"), "x = 'a:'\n|");
    assert_eq!(enter("a.rs", "fn f() { // }|"), "fn f() { // }\n    |");
    assert_eq!(
        enter("a.js", "xs.map((x) => {|"),
        "xs.map((x) => {
    |"
    );
    assert_eq!(enter("a.js", "  ab|   cd"), "  ab\n  |cd", "続きの空白とは二重にしない");
    assert_eq!(enter("a.js", "|  cd"), "\n|  cd");
    assert_eq!(enter("a.js", "\tf({|"), "\tf({\n\t\t|");
    assert_eq!(enter("a.txt", "- a|"), "- a\n|");
}

#[test]
fn shifting_with_a_number() {
    check("¦a\n\n  b|\nc", "C-u C-x Tab", "¦    a\n\n      b|\nc");
    check("¦    a\n  b|\nc", "C-u - 3 C-x Tab", "¦ a\nb|\nc");
}

#[test]
fn shifting_with_the_arrow_keys() {
    let mut h = Harness::new("¦a\nb|\nc");
    let hint = |h: &Harness| match h.frame().bottom {
        Bottom::Echo(hint) => hint,
        Bottom::Prompt { .. } => panic!("prompting"),
    };
    h.keys("C-x Tab");
    assert_eq!(hint(&h), "Indent rigidly: Use <Left> / <Right> to shift. <Enter> to exit.");
    h.keys("S-ArrowRight ArrowRight ArrowLeft ArrowLeft");
    assert_eq!(h.text(), "   a\n   b\nc");
    assert!(hint(&h).starts_with("Indent rigidly"), "続けている間は出しておく");
    h.keys("Enter");
    assert_eq!((h.text(), hint(&h)), ("   a\n   b\nc".into(), String::new()));
    assert_eq!(h.keys("C-/").text(), "a\nb\nc", "続けてずらした分は 1 回で戻る");
}

#[test]
fn any_other_key_ends_the_shifting_and_works_as_usual() {
    let mut h = Harness::new("a|b\nc");
    h.keys("C-x Tab ArrowRight C-n");
    assert_eq!(h.state(), " ab\nc|");
    assert_eq!(h.keys("ArrowLeft").state(), " ab\n|c");
    let mut h = Harness::new("a|b");
    h.keys("C-x Tab ArrowRight").type_text("x");
    assert_eq!(h.keys("ArrowLeft").state(), " a|xb");
    // 別々に始めた分は、別々に戻る
    let mut h = Harness::new("|a");
    h.keys("C-x Tab ArrowRight Enter C-x Tab ArrowRight Enter");
    assert_eq!(h.keys("C-/").text(), " a");
}

#[test]
fn commenting_the_region_either_way() {
    let mut h = file("a.rs", "¦// a\nb|");
    assert_eq!(h.command("comment-region").text(), "// // a\n// b");
    let mut h = file("a.rs", "¦// a\nb|");
    assert_eq!(h.command("uncomment-region").text(), "a\nb");
}

#[test]
fn lines_shift_back_by_a_tab_at_a_time() {
    let mut h = Harness::new("¦          a\n     b\nc|");
    h.keys("C-x Tab S-ArrowLeft");
    assert_eq!(h.text(), "      a\n b\nc");
    h.keys("S-ArrowLeft");
    assert_eq!(h.text(), "  a\nb\nc");
    h.keys("S-ArrowRight");
    assert_eq!(h.text(), "      a\n    b\n    c");
}

/// 言語ごとの読み方が、ファイルの名前から選ばれる。方言の中身は `transform` の試験で見る。
#[test]
fn each_language_is_read_in_its_own_way() {
    let hash = "x=${0##*/}";
    for name in ["a.sh", "a.yml", "Dockerfile", "nginx.conf", "a.conf"] {
        let mut h = Harness::default();
        h.open(name, &format!("{hash}|"));
        assert_eq!(h.keys("C-j").state(), format!("{hash}\n|"), "{name}");
    }
    // HTML の中のスクリプトでは、正規表現とテンプレートの中の括弧を数えない
    for name in ["a.html", "a.vue", "a.svelte"] {
        for line in ["s.split(/[(]/);", "s = `(${f()}`;", "<br/> f(a); // )"] {
            let mut h = Harness::default();
            h.open(name, &format!("    {line}|"));
            assert_eq!(h.keys("C-j").state(), format!("    {line}\n    |"), "{name}");
        }
    }
    for name in ["a.ps1", "a.pl"] {
        let mut h = Harness::default();
        h.open(name, "f($#a,# (|");
        assert_eq!(h.keys("C-j").state(), "f($#a,# (\n    |", "{name}");
    }
    let quoted = [
        ("a.java", r#"f("""a \""" ( b""")"#),
        ("a.groovy", r#"f('''a \''' ( b''')"#),
        ("a.dart", r#"f('''a ( b''')"#),
        ("a.kt", r#"f("""a ( \""")"#),
        ("a.scala", r#"f("""a ( "b"""")"#),
    ];
    for (name, line) in quoted {
        let mut h = Harness::default();
        h.open(name, &format!("{line}|"));
        assert_eq!(h.keys("C-j").state(), format!("{line}\n|"), "{name}");
    }
}
