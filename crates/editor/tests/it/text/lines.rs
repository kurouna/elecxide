//! 元: elecxzy `hooks/useSort.dom.test.ts`、`keybinds/LineFilterCommands.test.ts`、`EmacsCommands.commands.test.ts`

use testkit::Harness;

fn answered(marked: &str, command: &str, answer: &str) -> Harness {
    let mut h = Harness::new(marked);
    h.command(command).type_text(answer).keys("Enter");
    h
}

#[test]
fn deleting_duplicates() {
    let mut h = Harness::new("¦a\nb\na\nb|\na");
    assert_eq!(h.command("delete-duplicate-lines").text(), "a\nb\na");
    assert_eq!(h.message(), "Deleted 2 duplicate lines");
    let run = |prefix: &str| {
        let mut h = Harness::new("¦a\na\n\nb\n\na\n|");
        h.keys(prefix).keys("M-x").type_text("delete-duplicate-lines").keys("Enter");
        h.text()
    };
    assert_eq!(run("C-u"), "b\n\na\n");
    assert_eq!(run("C-u C-u"), "a\n\nb\n\na\n");
    assert_eq!(run("C-u C-u C-u"), "a\n\nb\n\n");
    assert_eq!(run("C-u 5"), "a\n\nb\n");
    let mut h = Harness::new("¦a\nb|");
    assert_eq!(h.command("delete-duplicate-lines").message(), "No duplicate lines found");
}

#[test]
fn filtering_lines() {
    let h = answered("a1\n|a2\nb\na3\n", "flush-lines", "a");
    assert_eq!((h.state().as_str(), h.message()), ("a1\n|b\n", "Deleted 2 matching lines"));
    let h = answered("¦a1\nb|\nb\n", "keep-lines", "a");
    assert_eq!((h.text().as_str(), h.message()), ("a1\nb\n", "Deleted 1 non-matching line"));
    let h = answered("|a\n", "flush-lines", "z");
    assert_eq!(h.message(), "No matching lines from the cursor to the end");
    // 誤った式は、確定できずに直せる
    let h = answered("|a\n", "flush-lines", "[");
    assert_eq!((h.editor.prompt().map(|p| p.1), h.text().as_str()), (Some("[".into()), "a\n"));
}

#[test]
fn aligning() {
    let h = answered("¦foo = 1;\nbar|baz = 2;\nx = 3;\n", "align-regexp", "=");
    assert_eq!((h.state().as_str(), h.message()), ("foo    = 1;\nbar|baz = 2;\nx = 3;\n", "Aligned 2 lines"));
    let h = answered("¦a = 1|", "align-regexp", "=");
    assert_eq!(h.message(), "No alignment needed for: =");
}

#[test]
fn trailing_whitespace() {
    let mut h = Harness::new("a |\nb \nc");
    assert_eq!(h.command("delete-trailing-whitespace").state(), "a|\nb\nc");
    assert_eq!(h.message(), "Deleted trailing whitespace on 2 lines");
    assert_eq!(h.command("delete-trailing-whitespace").message(), "No trailing whitespace to delete");
    let mut h = Harness::new("¦a \nb |\nc ");
    assert_eq!(h.command("delete-trailing-whitespace-region").text(), "a\nb\nc ");
}

#[test]
fn a_line_is_duplicated_even_with_a_selection() {
    let mut h = Harness::new("one\nt|wo¦\nthree");
    h.command("duplicate-line");
    assert_eq!(h.text(), "one\ntwo\ntwo\nthree");
}
