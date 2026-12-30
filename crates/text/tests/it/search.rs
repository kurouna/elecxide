//! elecxzy: src/utils/searchUtils.test.ts, searchUtils.findMatch.test.ts, searchUtils.fold.test.ts, searchRegexp.test.ts

use std::time::Instant;

use constants::text::SCAN_WINDOW_BYTES;
use proptest::prelude::*;
use text::{Pattern, Text, is_case_sensitive};

fn lit(q: &str) -> Pattern {
    Pattern::literal(q, false)
}

#[test]
fn upper_case_in_the_query_makes_it_case_sensitive() {
    assert!(!is_case_sensitive("abc", false));
    assert!(is_case_sensitive("aBc", false));
    assert!(is_case_sensitive("abc", true));
    let t = Text::from("foo FOO Foo");
    assert_eq!(lit("foo").find_forward(&t, 1), Some(4..7));
    assert_eq!(lit("Foo").find_forward(&t, 0), Some(8..11));
    assert_eq!(Pattern::literal("foo", true).find_forward(&t, 1), None);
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
    for (pattern, ends) in [("a.*", ""), ("a.*b", ""), (r"\w+$", "a\n")] {
        let pattern = Pattern::regexp(pattern, true).unwrap();
        let time = |len: usize| {
            let t = Text::from("a".repeat(len) + ends);
            let start = Instant::now();
            let _ = pattern.find_backward(&t, len);
            start.elapsed().as_secs_f64()
        };
        let (small, large) = (time(4_000), time(64_000));
        assert!(large < small.max(0.001) * 100., "{pattern:?}: {small} s -> {large} s");
    }
    let t = Text::from("a".repeat(100_000));
    assert_eq!(Pattern::regexp("a.*", true).unwrap().find_backward(&t, t.len()), Some(99_999..100_000));
}

proptest! {
    /// 後ろ向きは、`before` 以前に終わる一致のうち、いちばん後ろで始まるもの。
    #[test]
    fn backward_regexps_find_the_nearest_start(
        s in "[ab \n漢]{0,30}",
        far in 0usize..3,
        pattern in prop::sample::select(vec!["a", "a+", "a.*", "a*", "ab|b", r"\bab?", r"\Bb", "^a", "b$", r"a\s+b", "(?s)a.*b", ""]),
        before in 0usize..100,
    ) {
        // 窓より手前にしか一致が無いこともある
        let s = s + &"-".repeat(far * SCAN_WINDOW_BYTES);
        let t = Text::from(s.clone());
        let before = if far > 0 { t.len() } else { t.floor(before) };
        // `before` のある行より先の行は、無いものとする
        let end = s[before..].find('\n').map_or(s.len(), |i| before + i + 1);
        let s = &s[..end];
        let regex = regex::RegexBuilder::new(pattern).multi_line(true).build().unwrap();
        let near = s.char_indices().map(|(i, _)| i).chain([s.len()]).filter(|i| *i < 100 || *i + 1 >= s.len());
        let mut starts = near.filter_map(|i| regex.find_at(s, i).filter(|m| m.start() == i && m.end() <= before));
        let wanted = starts.next_back().map(|m| m.range());
        prop_assert_eq!(Pattern::regexp(pattern, true).unwrap().find_backward(&t, before), wanted);
    }
}
