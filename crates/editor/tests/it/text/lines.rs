//! 元: elecxzy `hooks/useSort.dom.test.ts`、`keybinds/LineFilterCommands.test.ts`、`EmacsCommands.commands.test.ts`

use proptest::prelude::*;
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

proptest! {
    /// 選んだ行の外は変わらず、中は、合う行と合わない行のどちらかだけが残る。
    #[test]
    fn filtering_touches_only_the_chosen_lines(
        lines in prop::collection::vec("[ab]{0,3}", 1..8), from in 0..8usize, to in 0..8usize, keeps in any::<bool>(),
    ) {
        let (from, to) = (from.min(to).min(lines.len()), from.max(to).min(lines.len()));
        prop_assume!(from < to);
        let part = |range: std::ops::Range<usize>| lines[range].iter().map(|l| format!("{l}\n")).collect::<String>();
        let (before, after) = (part(0..from), part(to..lines.len()));
        let mut h = Harness::new(&format!("{before}¦{}|{after}", part(from..to)));
        h.execute(if keeps { "keep-lines" } else { "flush-lines" }, &["a"]);
        let kept: String =
            lines[from..to].iter().filter(|l| l.contains('a') == keeps).map(|l| format!("{l}\n")).collect();
        prop_assert_eq!(h.text(), format!("{before}{kept}{after}"));
    }
}
