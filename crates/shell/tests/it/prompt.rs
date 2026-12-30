//! 元: elecxzy `src/utils/aiCliUtils.test.ts`

use proptest::prelude::*;
use shell::{is_over, prompt};

#[test]
fn either_side_can_stand_alone() {
    assert_eq!(prompt("  translate this  ", "", "Rust"), "translate this");
    assert_eq!(prompt("hello", "   \n  ", "Rust"), "hello");
    assert_eq!(prompt("   ", "line1\nline2\n", "Rust"), "line1\nline2");
    assert_eq!(prompt("  ", "  ", "Text"), "");
}

#[test]
fn the_region_is_fenced_under_the_instruction() {
    assert_eq!(prompt("英訳して", "こんにちは", "Text"), "英訳して\n\n```\nこんにちは\n```\n");
    assert_eq!(prompt("explain", "    a\n\tb\n", "C++"), "explain\n\n```c++\n    a\n\tb\n```\n");
    assert_eq!(prompt("x", "FROM a", "Protocol Buffers"), "x\n\n```\nFROM a\n```\n");
    assert_eq!(prompt("x", "```js\n1\n```", "Markdown"), "x\n\n````markdown\n```js\n1\n```\n````\n");
    assert!(prompt("x", "`````` then ```", "Text").contains("\n```````\n"));
    assert!(prompt("x", "call `foo()` here", "Text").contains("\n```\n"));
}

#[test]
fn characters_are_counted_not_bytes() {
    assert!(!is_over("あいう😀", 4));
    assert!(is_over("あいう😀e", 4));
    assert!(!is_over("anything", 0), "0 なら尋ねない");
    assert!(!is_over("", 1));
}

proptest! {
    /// 中身が何であっても、囲みを閉じる行は最後だけ。
    #[test]
    fn nothing_inside_closes_the_fence(region in "[`a\n]{1,40}") {
        prop_assume!(!region.trim().is_empty());
        let sent = prompt("do", &region, "Text");
        let fence = sent.lines().nth(2).unwrap_or_default().to_owned();
        let closing = sent.lines().skip(3).position(|l| l.trim_start().starts_with(&fence));
        prop_assert_eq!(closing, Some(sent.lines().count() - 4));
    }
}
