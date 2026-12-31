use compare::{Options, characters, hunks, hunks_until, key, lines};
use constants::compare::MAX_LINE_CHARS;
use proptest::prelude::*;

use crate::hunk;

const EXACT: Options = Options { ignore_whitespace: false, ignore_case: false };
const NO_SPACE: Options = Options { ignore_whitespace: true, ignore_case: false };
const NO_CASE: Options = Options { ignore_whitespace: false, ignore_case: true };

#[test]
fn an_empty_text_has_no_lines() {
    assert!(lines("").is_empty());
    assert_eq!(lines("a"), ["a"]);
    assert_eq!(lines("a\n"), ["a", ""]);
    assert_eq!(lines("\n"), ["", ""]);
}

/// 違う所を探している間も、やめられる。
#[test]
fn the_search_can_be_stopped() {
    for options in [EXACT, NO_SPACE] {
        assert_eq!(hunks_until(&["a", "b"], &["c", "d"], options, &|| true), None);
        assert!(hunks_until(&["a", "b"], &["c", "d"], options, &|| false).is_some());
    }
}

#[test]
fn a_key_drops_what_is_ignored() {
    assert_eq!(key("  A  b ", EXACT), "  A  b ");
    assert_eq!(key("\t if (x)  {  ", NO_SPACE), "if (x) {");
    assert_eq!(key("　あ　　い　", NO_SPACE), "あ い", "全角の空白");
    assert_eq!(key("Foo BAR ÉΣ", NO_CASE), "foo bar éς");
}

#[test]
fn hunks_name_the_lines_that_differ() {
    let of = |a: &str, b: &str| hunks(&lines(a), &lines(b), EXACT);
    assert_eq!(of("a\nb", "a\nb"), []);
    assert_eq!(of("", ""), []);
    assert_eq!(of("a\nc", "a\nb\nc"), [hunk(1..1, 1..2)]);
    assert_eq!(of("a\nb\nc", "a\nc"), [hunk(1..2, 1..1)]);
    assert_eq!(of("a\nx\nc", "a\ny\nc"), [hunk(1..2, 1..2)]);
    assert_eq!(of("", "a\nb"), [hunk(0..0, 0..2)]);
    assert_eq!(of("a", ""), [hunk(0..1, 0..0)]);
    assert_eq!(of("a\nb", "a\nb\n"), [hunk(2..2, 2..3)], "終わりの改行");
    assert_eq!(of("a\nb\nc\nd\ne", "a\nB\nc\nd\nE"), [hunk(1..2, 1..2), hunk(4..5, 4..5)]);
}

#[test]
fn ignored_differences_are_not_hunks() {
    assert_eq!(hunks(&["if (x)  {"], &["  if (x) {"], NO_SPACE), []);
    assert_eq!(hunks(&["Foo"], &["foo"], NO_CASE), []);
    assert_eq!(hunks(&["Foo"], &["foo"], EXACT).len(), 1);
}

/// 空白を無視しても、足した所は、見えている字下げで切る。
#[test]
fn ignoring_spaces_does_not_move_a_block() {
    let element = |id: u32| format!("    {{\n        \"id\": {id}\n    }},");
    let of =
        |ids: &[u32]| format!("[\n{}\n]", ids.iter().map(|id| element(*id)).collect::<Vec<_>>().join("\n"));
    let (a, b) = (of(&[1, 3]), of(&[1, 2, 3]));
    for options in [EXACT, NO_SPACE, NO_CASE] {
        assert_eq!(hunks(&lines(&a), &lines(&b), options), [hunk(4..4, 4..7)]);
    }
}

#[test]
fn characters_name_the_parts_that_differ() {
    let of = |a, b| characters(a, b).expect("short").map(|found| format!("{found:?}"));
    assert_eq!(of("return u;", "return Optional.of(u);"), ["[]", "[7..19, 20..21]"]);
    assert_eq!(of("abc", "abc"), ["[]", "[]"]);
    assert_eq!(of("", "ab"), ["[]", "[0..2]"]);
    assert_eq!(of("a😀b", "a😁b"), ["[1..5]", "[1..5]"], "文字を割らない");
    assert_eq!(of("f(&str)", "f(&Path)"), ["[3..6]", "[3..7]"], "たまたま同じ t では切らない");
    assert_eq!(of("か", "か\u{3099}"), ["[0..3]", "[0..6]"], "濁点だけを切り離さない");
    assert_eq!(of("a👨‍👩‍👧b", "a👨‍👩‍👦b"), ["[1..19]", "[1..19]"], "絵文字の並びを割らない");
    assert_eq!(of("🇯🇵🇺🇸", "🇯🇵🇫🇷"), ["[8..16]", "[8..16]"], "旗を割らない");
    assert_eq!(of("1ab2", "3ab4"), ["[0..4]", "[0..4]"], "2 文字だけ同じなら、まとめる");
    assert_eq!(of("1abc2", "3abc4"), ["[0..1, 4..5]", "[0..1, 4..5]"], "3 文字同じなら、分ける");
    assert_eq!(characters(&"x".repeat(MAX_LINE_CHARS + 1), "x"), None);
    assert!(characters(&"あ".repeat(MAX_LINE_CHARS), "x").is_some(), "文字の数で数える");
}

#[test]
fn large_inputs_finish() {
    let numbered = |c: char| (0..20_000).map(|i| format!("{c}{i}")).collect::<Vec<_>>().join("\n");
    let (a, b) = (numbered('a'), numbered('b'));
    assert_eq!(hunks(&lines(&a), &lines(&b), EXACT), [hunk(0..20_000, 0..20_000)]);
    let (x, y) = (format!("{a}\nx\n{a}"), format!("{a}\ny\n{a}"));
    assert_eq!(hunks(&lines(&x), &lines(&y), EXACT), [hunk(20_000..20_001, 20_000..20_001)]);
}

fn some_lines() -> impl Strategy<Value = Vec<&'static str>> {
    let line = prop::sample::select(vec!["", "a", "b", "c", "A", " a", "a ", "ab", "ba", "abc"]);
    prop::collection::vec(line, 0..30)
}

proptest! {
    /// 違う所は前から順で重ならず、空のものは無く、間の行は同じと見なせる。
    #[test]
    fn hunks_leave_equal_lines(a in some_lines(), b in some_lines(), ignore_whitespace: bool, ignore_case: bool) {
        let options = Options { ignore_whitespace, ignore_case };
        let (mut i, mut j) = (0, 0);
        let end = hunk(a.len()..a.len(), b.len()..b.len());
        for h in hunks(&a, &b, options).iter().chain([&end]) {
            prop_assert_eq!(h.old.start - i, h.new.start - j);
            for (x, y) in a[i..h.old.start].iter().zip(&b[j..h.new.start]) {
                prop_assert_eq!(key(x, options), key(y, options));
            }
            prop_assert!(h == &end || h.old.len() + h.new.len() > 0);
            (i, j) = (h.old.end, h.new.end);
        }
    }

    /// 違う文字を除けば、同じ並びになる。
    #[test]
    fn the_rest_of_the_characters_agree(x in "[abcあ😀]{0,20}", y in "[abcあ😀]{0,20}") {
        let [a, b] = characters(&x, &y).expect("short");
        let rest = |s: &str, changed: &[std::ops::Range<usize>]| {
            let mut s = s.to_owned();
            changed.iter().rev().for_each(|r| s.replace_range(r.clone(), ""));
            s
        };
        prop_assert_eq!(rest(&x, &a), rest(&y, &b));
    }
}
