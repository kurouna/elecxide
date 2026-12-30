use compare::{Hunk, Options, hunks, lines, replacement};
use proptest::prelude::*;
use text::Text;

fn edited(to: &str, at: std::ops::Range<usize>, from: &str, lines: std::ops::Range<usize>) -> String {
    let mut text = Text::from(to);
    let (range, with) = replacement(&text, at, &Text::from(from), lines);
    text.edit(&[(range, with)]);
    text.to_string()
}

#[test]
fn lines_are_replaced_whole() {
    let cases = [
        ("a\nb\nc", 1..2, "X", 0..1, "a\nX\nc"),
        ("a\nb\nc", 1..2, "X\nY", 0..2, "a\nX\nY\nc"),
        ("a\nb\nc", 2..3, "X", 0..1, "a\nb\nX"),
        ("a\nb\nc", 1..2, "", 0..0, "a\nc"),
        ("a\nb\nc", 2..3, "", 0..0, "a\nb"),
        ("a\nb\nc", 0..3, "", 0..0, ""),
        ("a\nb", 1..1, "X", 0..1, "a\nX\nb"),
        ("a\nb", 0..0, "X", 0..1, "X\na\nb"),
        ("a\nb", 2..2, "X", 0..1, "a\nb\nX"),
        ("", 0..0, "X\nY", 0..2, "X\nY"),
        ("a\n", 2..2, "X", 0..1, "a\n\nX"),
        ("a", 1..1, "\n", 0..1, "a\n"),
        ("a\n", 1..2, "", 0..0, "a"),
    ];
    for (to, at, from, lines, expected) in cases {
        assert_eq!(edited(to, at.clone(), from, lines), expected, "{to:?} {at:?}");
    }
}

fn some_text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["", "a", "b", "c", "ab", "あ", "😀"]), 0..20)
        .prop_map(|lines| lines.join("\n"))
}

proptest! {
    /// すべての違いを写せば、相手と同じになる。
    #[test]
    fn copying_every_hunk_makes_the_same_text(a in some_text(), b in some_text()) {
        let (mut old, mut new) = (Text::from(a.clone()), Text::from(b.clone()));
        let found = hunks(&lines(&a), &lines(&b), Options::default());
        let into = |h: &Hunk| replacement(&new, h.new.clone(), &old, h.old.clone());
        let to_new: Vec<_> = found.iter().map(into).collect();
        let to_old: Vec<_> =
            found.iter().map(|h| replacement(&old, h.old.clone(), &new, h.new.clone())).collect();
        new.edit(&to_new);
        old.edit(&to_old);
        prop_assert_eq!(new.to_string(), a);
        prop_assert_eq!(old.to_string(), b);
    }
}
