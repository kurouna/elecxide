//! elecxzy: Buffer.test.ts「行末検出と正規化」

use text::{LineEnding, normalize_newlines};

#[test]
fn detects_the_line_ending() {
    assert_eq!(LineEnding::detect("a\nb"), Some(LineEnding::Lf));
    assert_eq!(LineEnding::detect("a\r\nb"), Some(LineEnding::CrLf));
    assert_eq!(LineEnding::detect("a\rb"), Some(LineEnding::Cr));
    assert_eq!(LineEnding::detect("a\rb\nc\r\n"), Some(LineEnding::CrLf));
    assert_eq!(LineEnding::detect("a\rb\nc"), Some(LineEnding::Lf));
    assert_eq!(LineEnding::detect("abc"), None);
    assert_eq!(LineEnding::detect(""), None);
}

#[test]
fn normalizes_to_lf() {
    for (from, to) in [("a\r\nb\rc", "a\nb\nc"), ("\r\r\n\n", "\n\n\n"), ("漢\r字", "漢\n字"), ("x\r", "x\n")]
    {
        assert_eq!(normalize_newlines(from.into()), to);
    }
}

#[test]
fn text_without_cr_is_not_copied() {
    let s = String::from("a\nb");
    let ptr = s.as_ptr();
    let normalized = normalize_newlines(s);
    assert_eq!(normalized.as_ptr(), ptr);
}

#[test]
fn mixed_endings_are_noticed() {
    for s in ["", "a", "a\nb\n", "a\r\nb\r\n", "a\rb\r"] {
        assert!(!LineEnding::is_mixed(s), "{s:?}");
    }
    for s in ["a\r\nb\n", "a\nb\rc", "a\r\nb\rc"] {
        assert!(LineEnding::is_mixed(s), "{s:?}");
    }
}
