//! 元: elecxzy `core/Buffer.test.ts` (mark)、`core/Register.test.ts`

use testkit::{Harness, check};

#[test]
fn setting_and_dropping_the_mark() {
    let mut h = Harness::new("a|bc");
    assert_eq!(h.keys("C-Space").message(), "Mark set");
    assert_eq!(h.keys("C-f").state(), "a¦b|c");
    assert_eq!(h.keys("C-g").message(), "Quit");
    assert_eq!(h.state(), "ab|c");
    h.keys("C-Space C-Space");
    assert_eq!((h.state().as_str(), h.message()), ("ab|c", "Mark deactivated"));
}

#[test]
fn popping_returns_to_earlier_marks() {
    let mut h = Harness::new("|abcdef");
    h.keys("C-Space C-g C-f C-f C-Space C-g C-e C-u C-Space");
    assert_eq!(h.state(), "|abcdef");
    let mut h = Harness::new("|a");
    assert_eq!(h.keys("C-u C-Space").message(), "Mark ring empty");
}

#[test]
fn exchanging_and_selecting_all() {
    check("a¦bc|d", "C-x C-x", "a|bc¦d");
    check("a|b", "C-x h", "|ab¦");
}

#[test]
fn shifted_arrows_select() {
    check("a|bcd", "S-ArrowRight S-ArrowRight", "a¦bc|d");
    // 選択は、Shift なしの矢印では消えない
    check("a|bcd", "S-ArrowRight ArrowRight", "a¦bc|d");
    check("ab|", "S-Backspace", "a|");
}

#[test]
fn the_mark_follows_edits_before_it() {
    check("ab|c", "C-Space C-g C-a x C-x C-x", "x¦ab|c");
}

#[test]
fn registers() {
    let mut h = Harness::new("¦ab|c");
    h.keys("C-x r s a C-e C-x r i a");
    assert_eq!(h.text(), "abcab");
    h.keys("M-< C-f C-x r Space p M-> C-x r j p");
    assert_eq!(h.state(), "a|bcab");
    assert_eq!(h.keys("C-x r i z").message(), "Register z is empty");
    assert_eq!(h.keys("C-x r i p").message(), "Register does not contain text");
}

#[test]
fn a_layout_in_a_register() {
    let mut h = Harness::new("|a");
    h.keys("C-x 3 C-x r w w C-x 1 C-x r j w");
    assert_eq!(h.frame().windows.len(), 2);
}

#[test]
fn counting() {
    let mut h = Harness::new("¦foo bar\nbaz|");
    assert_eq!(h.keys("M-=").message(), "Region has 2 lines, 3 words, and 11 characters.");
    let mut h = Harness::new("a|あ");
    assert_eq!(h.keys("C-x =").message(), "Char: あ (U+3042) point=2 of 2");
}
