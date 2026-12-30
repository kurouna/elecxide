//! 元: elecxzy `hooks/useRegion.dom.test.ts`

use proptest::prelude::*;
use text::Text;
use transform::expand;

/// `|` の位置から広げていったときの選択。
fn steps(marked: &str) -> Vec<String> {
    let at = marked.find('|').expect("a cursor");
    let source = marked.replacen('|', "", 1);
    let text = Text::from(source.as_str());
    let mut range = at..at;
    let mut found = Vec::new();
    while let Some(next) = expand(&text, range) {
        found.push(source[next.clone()].to_owned());
        range = next;
    }
    found
}

#[test]
fn from_a_word_out_to_the_buffer() {
    assert_eq!(
        steps("f(a, [b|c, d])\nx"),
        [
            "bc",
            "bc, d",
            "[bc, d]",
            "a, [bc, d]",
            "(a, [bc, d])",
            "f(a, [bc, d])",
            "f(a, [bc, d])\n",
            "f(a, [bc, d])\nx"
        ]
    );
}

#[test]
fn quotes_and_tokens_on_the_line() {
    let found = steps(r#"x = "a \" b|c";"#);
    assert_eq!(found[1..3], [r#"a \" bc"#, r#""a \" bc""#]);
    assert_eq!(steps("c: #ff|00aa;")[..3], ["00", "ff00aa", "#ff00aa"]);
    assert!(steps("see https://a.b/c?d=|1 now").contains(&"https://a.b/c?d=1".to_owned()));
}

#[test]
fn the_lines_of_the_same_depth() {
    let found = steps("if a:\n    b|\n      c\n    d\ne");
    assert!(found.contains(&"    b\n      c\n    d".to_owned()), "{found:?}");
}

#[test]
fn an_open_bracket_at_the_cursor_counts() {
    assert_eq!(steps("a |(b) c")[1], "(b)");
}

proptest! {
    #[test]
    fn it_always_grows_until_the_whole_buffer(s in "[a(){}\\[\\]\"'\\\\ \\nあ#1]{0,40}", at in any::<prop::sample::Index>()) {
        let text = Text::from(s.as_str());
        let at = text.floor(at.index(s.len() + 1));
        let mut range = at..at;
        while let Some(next) = expand(&text, range.clone()) {
            prop_assert!(next.start <= range.start && next.end >= range.end && next.len() > range.len());
            prop_assert!(s.get(next.clone()).is_some());
            range = next;
        }
        prop_assert_eq!(range, 0..s.len());
    }
}
