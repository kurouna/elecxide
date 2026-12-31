//! 元: elecxzy `keybinds/EmacsCommands.markdownList.test.ts`

use testkit::Harness;

fn check(before: &str, keys: &str, after: &str) {
    let mut h = Harness::default();
    h.open("a.md", before);
    assert_eq!(h.keys(keys).state(), after, "{before} {keys}");
}

#[test]
fn enter_continues_a_list() {
    check("- a|", "Enter", "- a\n- |");
    check("  2. a|", "Enter", "  2. a\n  3. |");
    check("- [x] a|", "Enter", "- [x] a\n- [ ] |");
    check("- ab|  cd\nz", "Enter", "- ab\n- |cd\nz");
    check("- a\n- |", "Enter", "- a\n|");
    check("- a|", "Enter Enter", "- a\n|");
    check("- a|", "Enter C-_", "- a|");
    check("- a|", "Enter b Enter Enter c", "- a\n- b\nc|");
}

#[test]
fn elsewhere_enter_is_a_newline() {
    check("a|", "Enter", "a\n|");
    check("- a|", "C-u 2 Enter", "- a\n\n|");
    check("- |a¦b", "Enter", "- \n|b");
    check("- a|", "C-j", "- a\n|");
    let mut h = Harness::new("- a|");
    assert_eq!(h.keys("Enter").state(), "- a\n|", "Markdown でなければ、続けない");
}

#[test]
fn a_locked_list_is_not_continued() {
    let mut h = Harness::default();
    h.open("a.md", "- a|");
    h.command("read-only-mode").keys("Enter");
    assert_eq!(h.state(), "- a|");
}
