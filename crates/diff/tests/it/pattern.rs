use diff::Pattern;
use proptest::prelude::*;

use crate::least;

fn common(a: &str, b: &str) -> usize {
    Pattern::new(a).common(b)
}

#[test]
fn small_cases() {
    assert_eq!(common("", ""), 0);
    assert_eq!(common("", "abc"), 0);
    assert_eq!(common("abc", ""), 0);
    assert_eq!(common("ABCABBA", "CBABAC"), 4);
    assert_eq!(common("旧API: 次の版", "新API: 次の次の版"), 8);
}

/// 64 文字の境で繰り上がるのが、足した分からでも、前の桁からでも、次へ伝わる。
#[test]
fn carries_cross_words() {
    let line = "a".repeat(64) + &"b".repeat(64) + "a";
    assert_eq!(common(&line, "aa"), 2);
    assert_eq!(common(&line, &line), 129);
}

/// 前に比べた行の跡は残らない。
#[test]
fn a_pattern_can_be_used_again() {
    let mut pattern = Pattern::new("let config = load();");
    assert_eq!(pattern.common("let config = load();"), 20);
    assert_eq!(pattern.common("###"), 0);
    assert_eq!(pattern.common("load"), 4);
}

proptest! {
    /// 64 文字ごとの境を越えても、総当たりの答えと同じ。
    #[test]
    fn it_agrees_with_the_table(a in "[ab あ😀]{0,200}", b in "[ab あ😀c]{0,200}") {
        let [x, y] = [&a, &b].map(|s| s.chars().collect::<Vec<_>>());
        prop_assert_eq!(common(&a, &b) * 2 + least(&x, &y), x.len() + y.len());
    }
}
