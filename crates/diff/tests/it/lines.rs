use diff::{Change, lines};
use proptest::prelude::*;

use crate::{change, check, least, size};

fn of(old: &str, new: &str) -> Vec<Change> {
    lines(&old.lines().collect::<Vec<_>>(), &new.lines().collect::<Vec<_>>())
}

/// 足した行を、そのまま並べる。
fn added(old: &str, new: &str) -> Vec<String> {
    let all: Vec<_> = new.lines().collect();
    of(old, new).into_iter().map(|c| all[c.new].join("\n")).collect()
}

#[test]
fn a_function_is_added_whole() {
    let a = "fn a() {\n    x\n}\n";
    let b = "fn b() {\n    x\n}\n";
    let c = "fn c() {\n    x\n}\n";
    let whole = |body: &str| vec![body.trim_end().to_owned()];
    assert_eq!(added(&format!("{a}{c}"), &format!("{a}{b}{c}")), whole(b), "間に空の行が無くても");
    assert_eq!(added(&format!("{a}\n{c}"), &format!("{a}\n{b}\n{c}")), [b], "空の行は後ろに付く");
    assert_eq!(added(a, &format!("{a}{b}")), whole(b), "終わりに足す");
    assert_eq!(added(c, &format!("{a}{c}")), whole(a), "始めに足す");
}

#[test]
fn a_block_is_added_whole() {
    let old = "do {\n    if a {\n        p\n    }\n    end\n}";
    let new = "do {\n    if a {\n        p\n    }\n    if b {\n        p\n    }\n    end\n}";
    assert_eq!(added(old, new), ["    if b {\n        p\n    }"]);
    let old = "def a():\n    x\ndef c():\n    x";
    let new = "def a():\n    x\ndef b():\n    x\ndef c():\n    x";
    assert_eq!(added(old, new), ["def b():\n    x"]);
}

#[test]
fn a_removed_block_is_shown_the_same_way() {
    let (a, b) = ("fn a() {\n    x\n}\n", "fn b() {\n    x\n}\n");
    assert_eq!(of(&format!("{a}{b}{a}"), &format!("{a}{a}")), [change(3..6, 3..3)]);
}

/// 相手に無い行がいくつ挟まっても、残りの行は対応する。
#[test]
fn lines_found_on_one_side_do_not_hide_the_rest() {
    let old: Vec<_> =
        (0..5000).map(|i| if i % 3 == 0 { format!("old {i}") } else { format!("{i}") }).collect();
    let new: Vec<_> =
        (0..5000).map(|i| if i % 3 == 0 { format!("new {i}") } else { format!("{i}") }).collect();
    let (a, b): (Vec<_>, Vec<_>) = (old.iter().map(|s| &**s).collect(), new.iter().map(|s| &**s).collect());
    let found = lines(&a, &b);
    assert_eq!(found.len(), 1667);
    assert!(found.iter().all(|c| c.old.len() == 1 && c.old == c.new));
}

/// 同じ行ばかりの大きなファイルでも、違う所ごとに端まで行かない。
#[test]
fn long_repetitions_finish() {
    let old = vec!["a"; 200_000];
    let mut new = old.clone();
    (0..2000).for_each(|i| new[i * 100] = "b");
    let found = lines(&old, &new);
    assert!(check(&old, &new, &found));
    assert!(size(&found) <= 4000 + 2);
}

fn some_lines() -> impl Strategy<Value = Vec<&'static str>> {
    let line = prop::sample::select(vec!["", "a", "b", "{", "}", "  a", "  b", "  {", "  }", "    a"]);
    prop::collection::vec(line, 0..50)
}

proptest! {
    /// ずらしても、書き換えの正しさと少なさは変わらない。
    #[test]
    fn moving_keeps_the_changes_right_and_small(a in some_lines(), b in some_lines()) {
        let found = lines(&a, &b);
        prop_assert!(check(&a, &b, &found), "{found:?}");
        prop_assert_eq!(size(&found), least(&a, &b));
    }

    /// 違いが多く、行に番号を付けて比べるときも同じ。前と後ろには、番号を付けない同じ所がある。
    #[test]
    fn many_differences_are_right_and_small(
        a in prop::collection::vec(0u8..40, 90..160), b in prop::collection::vec(20u8..60, 90..160),
        head in 0usize..5, tail in 0usize..5,
    ) {
        let whole = |middle: &[u8]| -> Vec<String> {
            let middle = middle.iter().map(|n| format!("{}{n}", " ".repeat(usize::from(n % 3))));
            let same = |n| (0..n).map(|i| format!("same {i}"));
            same(head).chain(middle).chain(same(tail)).collect()
        };
        let (a, b) = (whole(&a), whole(&b));
        let [a, b] = [&a, &b].map(|lines| lines.iter().map(String::as_str).collect::<Vec<_>>());
        let found = lines(&a, &b);
        prop_assert!(check(&a, &b, &found), "{found:?}");
        prop_assert_eq!(size(&found), least(&a, &b));
    }

    /// 向きを逆にしても、書き換えの量は同じ。
    #[test]
    fn both_directions_agree(a in some_lines(), b in some_lines()) {
        prop_assert_eq!(size(&lines(&a, &b)), size(&lines(&b, &a)));
    }
}
