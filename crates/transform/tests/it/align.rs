//! 元: elecxzy `utils/alignUtils.test.ts`

use proptest::prelude::*;
use text::{Pattern, Text};
use transform::align;

use crate::apply;

fn aligned_with(source: &str, pattern: &str, tab_width: usize) -> (String, usize) {
    let text = Text::from(source);
    let pattern = Pattern::regexp(pattern, true).expect("valid");
    let (edits, count) = align(&text, 0..text.line_count(), &pattern, tab_width);
    (apply(source, &edits), count)
}

fn aligned(source: &str, pattern: &str) -> String {
    aligned_with(source, pattern, 4).0
}

#[test]
fn the_first_match_of_each_line_gets_the_same_column() {
    let (text, count) = aligned_with("foo = 1;\nbarbaz = 2;\nx = 3;", "=", 4);
    assert_eq!((text.as_str(), count), ("foo    = 1;\nbarbaz = 2;\nx      = 3;", 3));
    assert_eq!(aligned("foo      = 1;\nbarbaz = 2;", "="), "foo    = 1;\nbarbaz = 2;");
    assert_eq!(aligned("foo=1;\nbarbaz=2;", "="), "foo    =1;\nbarbaz =2;");
    assert_eq!(aligned("a = b = c;\nlonger = d;", "="), "a      = b = c;\nlonger = d;");
    assert_eq!(aligned("foo\t= 1;\nbarbaz = 2;", "="), "foo    = 1;\nbarbaz = 2;");
    assert_eq!(aligned("foo    = 1;", "="), "foo = 1;");
}

#[test]
fn lines_without_a_match_stay() {
    let (text, count) = aligned_with("foo = 1;\n// comment\nbarbaz = 2;", "=", 4);
    assert_eq!((text.as_str(), count), ("foo    = 1;\n// comment\nbarbaz = 2;", 2));
    assert_eq!(aligned_with("foo\nbar", "=", 4), ("foo\nbar".into(), 0));
    // 行頭どうしと、空の一致は揃えない
    assert_eq!(aligned_with("| a | b |\n| c | d |", r"\|", 4).1, 0);
    assert_eq!(aligned_with("foo = 1;\nbarbaz = 2;", "x*", 4).1, 0);
}

#[test]
fn columns_count_wide_characters_and_tabs() {
    assert_eq!(aligned("あい = 1;\nabc = 2;", "="), "あい = 1;\nabc  = 2;");
    assert_eq!(aligned("\tab = 1;\nabcdefg = 2;", "="), "\tab  = 1;\nabcdefg = 2;");
    assert_ne!(aligned_with("\ta = 1;\nabcd = 2;", "=", 8).0, aligned("\ta = 1;\nabcd = 2;", "="));
}

#[test]
fn any_pattern_works() {
    assert_eq!(aligned("a = 1; // one\nlonger = 2; // two", "//"), "a = 1;      // one\nlonger = 2; // two");
    assert_eq!(aligned("foo: 1\nbarbaz: 2", "[:=]"), "foo    : 1\nbarbaz : 2");
    assert_eq!(aligned("a 😀\nbbb c", ".$"), "a   😀\nbbb c");
}

proptest! {
    #[test]
    fn only_spaces_change(names in prop::collection::vec("[a-z]{1,8}( = 1;)?", 1..8)) {
        let source = names.join("\n");
        let after = aligned(&source, "=");
        let columns: Vec<_> = after.lines().filter_map(|l| l.find('=')).collect();
        prop_assert!(columns.windows(2).all(|c| c[0] == c[1]));
        prop_assert_eq!(after.replace(' ', ""), source.replace(' ', ""));
    }
}
