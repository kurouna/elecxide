//! elecxzy: src/utils/searchUtils.test.ts, searchUtils.findMatch.test.ts, searchUtils.fold.test.ts, searchRegexp.test.ts

use constants::text::SCAN_WINDOW_BYTES;
use proptest::prelude::*;
use stopwatch::time;
use text::{Pattern, Text};

fn lit(q: &str) -> Pattern {
    Pattern::literal(q, false)
}

#[test]
fn upper_case_in_the_query_makes_it_case_sensitive() {
    let t = Text::from("foo FOO Foo");
    assert_eq!(lit("foo").find_forward(&t, 1), Some(4..7));
    assert_eq!(lit("Foo").find_forward(&t, 0), Some(8..11));
    assert_eq!(Pattern::literal("foo", true).find_forward(&t, 1), None);
}

/// 元: elecxzy `src/utils/grep/smartCase.test.ts`
#[test]
fn only_letters_to_look_for_count_as_capitals() {
    let ignores = |query: &str| {
        let pattern = Pattern::regexp(query, false).unwrap_or_else(|e| panic!("{query}: {e}"));
        !pattern.is_case_sensitive()
    };
    for query in [
        r"\W+",
        r"a\Sb",
        r"\Bx",
        r"\Ax",
        r"\P{L}",
        r"\p{Lu}",
        r"\pL",
        r"\x0A",
        r"\x{1F}",
        r"\u004A",
        r"\U0001F600",
        r"(?<Foo>x)",
        r"(?P<Foo>x)",
        r"(?U)x",
        r"\\d",
    ] {
        assert!(ignores(query), "{query}");
    }
    for query in [r"\wA", r"\x0aB", r"(?<foo>A)", r"(?U:A)", r"[A-Z]", r"[(?<A]", r"\\D", r"\pLA", r"(?:A)"] {
        assert!(!ignores(query), "{query}");
    }
    assert!(Pattern::literal(r"\W", false).is_case_sensitive(), "文字列なら、そのまま探す");
    assert_eq!(
        Pattern::regexp(r"\Wfoo", false).expect("regexp").find_forward(&Text::from("a Foo"), 0),
        Some(1..5)
    );
}

#[test]
fn metacharacters_are_literal() {
    let t = Text::from("a.b axb $1 (x)");
    assert_eq!(lit("a.b").find_forward(&t, 1), None);
    assert_eq!(lit("$1").find_forward(&t, 0), Some(8..10));
    assert_eq!(lit("(x)").find_forward(&t, 0), Some(11..14));
}

#[test]
fn backward_finds_overlapping_matches_that_end_before_the_limit() {
    let t = Text::from("aaa");
    assert_eq!(lit("aa").find_backward(&t, 3), Some(1..3));
    assert_eq!(lit("aa").find_backward(&t, 2), Some(0..2));
    assert_eq!(lit("aa").find_backward(&t, 1), None);
}

#[test]
fn folding_does_not_move_positions() {
    // İ は小文字にすると長さが変わる。位置は元の本文のまま
    let t = Text::from("İİ abc");
    assert_eq!(lit("ABC".to_lowercase().as_str()).find_forward(&t, 0), Some(5..8));
}

#[test]
fn finds_matches_across_the_window() {
    let pad = "x".repeat(SCAN_WINDOW_BYTES - 2);
    let t = Text::from(format!("{pad}needle{pad}"));
    let want = Some(pad.len()..pad.len() + 6);
    assert_eq!(lit("needle").find_forward(&t, 0), want);
    assert_eq!(lit("needle").find_backward(&t, t.len()), want);
}

#[test]
fn regexp_lines_groups_and_errors() {
    let t = Text::from("one 1\ntwo 22\n");
    let p = Pattern::regexp(r"^(\w+) (\d+)$", false).unwrap();
    assert_eq!(p.groups(), 2);
    assert_eq!(p.find_forward(&t, 1), Some(6..12));
    assert_eq!(p.find_backward(&t, 12), Some(6..12));
    assert_eq!(p.find_backward(&t, 11), Some(0..5));
    let e = Pattern::regexp("(", false).unwrap_err().to_string();
    assert!(!e.contains('\n') && !e.is_empty(), "{e}");
}

proptest! {
    #[test]
    fn same_as_searching_the_whole_string(s in "[ab漢\n]{0,40}", q in "[ab漢]{1,3}", at in 0usize..130) {
        let t = Text::from(s.clone());
        let at = t.floor(at);
        prop_assert_eq!(lit(&q).find_forward(&t, at), s[at..].find(&q).map(|i| at + i..at + i + q.len()));
        prop_assert_eq!(lit(&q).find_backward(&t, at), s[..at].rfind(&q).map(|i| i..i + q.len()));
    }
}

/// 後ろ向きでも、時間は行の長さに比例する。長さを 16 倍にして、2 乗 (256 倍) にはならないことを見る。
#[test]
fn backward_regexps_take_linear_time() {
    // 最後の 1 つは、一致が探す所の終わりをまたぐ
    for (pattern, ends) in [("a.*", ""), ("a.*b", ""), (r"\w+$", "a\n"), ("a.*b|c", "cb")] {
        let pattern = Pattern::regexp(pattern, true).unwrap();
        let taken = |len: usize| {
            let t = Text::from("a".repeat(len) + ends);
            time(|| pattern.find_backward(&t, len)).1.as_secs_f64()
        };
        let (small, large) = (taken(4_000), taken(64_000));
        assert!(large < small.max(0.001) * 100., "{pattern:?}: {small} s -> {large} s");
    }
    let t = Text::from("a".repeat(100_000));
    assert_eq!(Pattern::regexp("a.*", true).unwrap().find_backward(&t, t.len()), Some(99_999..100_000));
}

/// 探す所の終わりをまたぐ一致があっても、その手前で終わる一致を見つける。終わりの条件は、その先の文字を見て決める。
#[test]
fn a_match_across_the_limit_hides_nothing() {
    let long = "a".repeat(20) + "cb";
    for (s, pattern, before, wanted) in [
        ("abac", "a.*a|b.*$|a", 3, Some(2..3)),
        (&long, "a.*b|c", 21, Some(20..21)),
        ("ab", "a$|a", 1, Some(0..1)),
        ("ab", "a$", 1, None),
        ("a\nb", "a$", 1, Some(0..1)),
        ("ab", r"a\b", 1, None),
        ("ab", r"a\B", 1, Some(0..1)),
        ("a", r"a\B", 1, None),
        ("a\n", r"a\z", 1, None),
        ("a", r"a\z", 1, Some(0..1)),
        // 注釈で終わる式
        ("aab", "(?x) a # note", 2, Some(1..2)),
        // 選ぶ順は、式に書いた順のまま
        ("xabc", "abc|ab|a", 3, Some(1..3)),
    ] {
        let found = Pattern::regexp(pattern, true).unwrap().find_backward(&Text::from(s), before);
        assert_eq!(found, wanted, "{pattern} in {s:?} before {before}");
    }
}

const PATTERNS: &[&str] = &[
    "a",
    "a+",
    "a.*",
    "a*",
    "ab|b",
    r"\bab?",
    r"\Bb",
    "^a",
    "b$",
    r"a\s+b",
    "(?s)a.*b",
    "",
    "a.*a|b.*$|a",
    r"a.*b\b|a\B",
    r"a\z|b",
];

proptest! {
    /// 後ろ向きは、`before` 以前に終わる一致のうち、いちばん後ろで始まるもの。
    #[test]
    fn backward_regexps_find_the_nearest_start(
        s in "[ab \n漢]{0,30}",
        far in prop::sample::select(vec![0usize, 0, 0, 0, 0, 0, 0, 1, 2]),
        pattern in prop::sample::select(PATTERNS),
        before in 0usize..100,
    ) {
        // 窓より手前にしか一致が無いこともある
        let s = s + &"-".repeat(far * SCAN_WINDOW_BYTES);
        let t = Text::from(s.clone());
        let before = if far > 0 { t.len() } else { t.floor(before) };
        let found = Pattern::regexp(pattern, true).unwrap().find_backward(&t, before);
        // 始まりと終わりの組を、1 つずつ確かめる。終わりのすぐ後ろまでの本文で、そこで終わる一致だけを見る
        let build = |p: String| regex::RegexBuilder::new(&p).multi_line(true).build().unwrap();
        let (inside, at_end) = (build(format!(r"(?:{pattern})(?s:.)\z")), build(format!(r"(?:{pattern})\z")));
        let is_match = |start: usize, end: usize| {
            let (regex, end) = s[end..].chars().next().map_or((&at_end, end), |c| (&inside, end + c.len_utf8()));
            regex.find_at(&s[..end], start).is_some_and(|m| m.start() == start)
        };
        // 足した `-` の並びでは、終わりだけを見る
        let last = t.len() - far * SCAN_WINDOW_BYTES;
        let places: Vec<_> = (0..=before).rev().filter(|i| s.is_char_boundary(*i) && (*i <= last || *i == before)).collect();
        let ends = |start: usize| places.iter().copied().filter(move |end| *end >= start);
        let nearest = places.iter().copied().find(|start| ends(*start).any(|end| is_match(*start, end)));
        prop_assert_eq!(found.as_ref().map(|m| m.start), nearest);
        if let Some(m) = found {
            prop_assert!(m.end <= before && is_match(m.start, m.end), "{:?}", m);
        }
    }
}

proptest! {
    /// 一部だけを読んでも、全体を読んだときと同じ所が見つかる。
    #[test]
    fn a_part_shows_the_matches_of_the_whole(
        s in "[ab \n漢]{0,60}",
        pattern in prop::sample::select(PATTERNS),
        from in 0usize..200,
        len in 0usize..40,
    ) {
        let t = Text::from(s.clone());
        let range = t.clip(from..from + len);
        let pattern = Pattern::regexp(pattern, true).unwrap();
        let whole = pattern.matches_in(&s).filter(|m| !m.is_empty() && m.start < range.end && range.start < m.end);
        prop_assert_eq!(pattern.matches_across(&t, range.clone()), whole.collect::<Vec<_>>());
    }
}

/// とても長い行でも、読むのは近くだけ。
#[test]
fn matches_across_a_long_line_are_found_nearby() {
    let t = Text::from("ab".repeat(1_000_000));
    let found = Pattern::literal("ab", true).matches_across(&t, 1_000_000..1_000_010);
    assert_eq!((found.first().cloned(), found.len()), (Some(1_000_000..1_000_002), 5));
    let edges = Pattern::regexp("^a|b$", true).unwrap();
    assert!(edges.matches_across(&t, 1_000_000..1_000_010).is_empty(), "行の途中に、行の端は無い");
}

/// どれか 1 つを探す検索は、前にも後ろにも、1 つずつ探したいちばん近いものを見つける。
#[test]
fn any_of_some_words() {
    let text = Text::from("き 記者 KISHA きしゃ (a|b)");
    let pattern = Pattern::any_of(&["きしゃ", "記者", "kisha", "(a|b)", "き"], false);
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(m) = pattern.find_forward(&text, at) {
        at = m.end;
        found.push(text.slice(m).into_owned());
    }
    assert_eq!(found, ["き", "記者", "KISHA", "きしゃ", "(a|b)"]);
    let last = pattern.find_backward(&text, text.len() - "(a|b)".len()).expect("match");
    assert_eq!(text.slice(last), "きしゃ");
    let nothing = Pattern::any_of(&[] as &[&str], false);
    assert_eq!((nothing.find_forward(&text, 0), nothing.find_backward(&text, text.len())), (None, None));
    assert!(Pattern::any_of(&["kisha"], true).find_forward(&text, 0).is_none());
    // 読む窓の境目にかかる一致
    let far = Text::from(format!("{}記者", "あ".repeat(100_000)).as_str());
    assert_eq!(pattern.find_forward(&far, 0).map(|m| m.start), Some(300_000));
}
