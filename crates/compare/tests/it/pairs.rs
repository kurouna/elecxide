use compare::{Options, Pair, hunks, pairs};
use constants::compare::{MAX_LINE_CHARS, MAX_PAIRING_CELLS, MAX_PAIRING_CHARS};

use crate::hunk;

#[test]
fn similar_lines_are_put_side_by_side() {
    let a = ["x", "// 旧API: 次の版で削除", "public int count() {", "y"];
    let b = ["x", "public int size() {", "y"];
    let found = hunks(&a, &b, Options::default());
    assert_eq!(found, [hunk(1..3, 1..2)]);
    assert_eq!(pairs(&a, &b, &found[0]), [Pair::Old(1), Pair::Both(2, 1)]);
}

/// 先にある少し似た行より、後にあるよく似た行と組む。
#[test]
fn the_most_similar_line_is_chosen() {
    let a =
        [r#"let name = "world";"#, r#"println!("Hello, {name}");"#, r#"let config = load("config.json");"#];
    let b = [r#"let config = load(Path::new("config.json"));"#];
    assert_eq!(pairs(&a, &b, &hunk(0..3, 0..1)), [Pair::Old(0), Pair::Old(1), Pair::Both(2, 0)]);
    assert_eq!(pairs(&b, &a, &hunk(0..1, 0..3)), [Pair::New(0), Pair::New(1), Pair::Both(0, 2)]);
}

/// 1 行と 1 行。組になれば真。
fn is_pair(a: &str, b: &str) -> bool {
    pairs(&[a], &[b], &hunk(0..1, 0..1)) == [Pair::Both(0, 0)]
}

#[test]
fn only_similar_lines_are_paired() {
    assert!(is_pair("", ""));
    assert!(is_pair("abcd", "abxx"));
    assert!(is_pair("旧い版", "新い版"));
    assert!(!is_pair("abc", "xyz"));
    assert!(!is_pair("abcd", "axxx"));
    assert!(!is_pair("", "a"));
}

/// 行の中の違いを求めないほど長くても、似ていれば並べる。
#[test]
fn long_lines_are_paired_too() {
    let line = "あ".repeat(MAX_LINE_CHARS);
    assert!(is_pair(&(line.clone() + "い"), &(line.clone() + "うえ")));
    assert!(!is_pair(&(line + "い"), &"x".repeat(MAX_LINE_CHARS)));
}

/// 足しただけか消しただけなら、探すものは無い。どれほど多くても、すぐに並ぶ。
#[test]
fn one_sided_hunks_are_listed() {
    let many = vec!["x"; 300_000];
    assert!(pairs(&[], &many, &hunk(0..0, 0..300_000)).into_iter().eq((0..300_000).map(Pair::New)));
    assert!(pairs(&many, &[], &hunk(0..300_000, 0..0)).into_iter().eq((0..300_000).map(Pair::Old)));
    assert_eq!(pairs(&["a"], &["a"], &hunk(1..1, 1..1)), []);
}

/// 似た行を探さないときは、似ていなくても順番どおりに並べる。
#[test]
fn a_very_long_line_is_paired_in_order() {
    let [a, b] = ["a", "b"].map(|c| c.repeat(MAX_PAIRING_CHARS));
    assert!(!is_pair(&a, &b));
    assert!(is_pair(&(a + "a"), &b));
}

/// 旧の 1 行目が消えて、残りが少しずつ書き換わった、`n` 行。
fn shifted(n: usize, width: usize) -> Vec<Pair> {
    let a: Vec<_> = (0..n).map(|i| format!("{:03}|", i * 397 % 1000).repeat(width / 4)).collect();
    let b: Vec<_> = a[1..].iter().map(|line| format!("{line}z")).collect();
    let [a, b] = [&a, &b].map(|lines| lines.iter().map(String::as_str).collect::<Vec<_>>());
    pairs(&a, &b, &hunk(0..n, 0..n - 1))
}

#[test]
fn a_large_block_is_paired_by_likeness() {
    let mut expected = vec![Pair::Old(0)];
    expected.extend((1..150).map(|i| Pair::Both(i, i - 1)));
    assert_eq!(shifted(150, 100), expected);
}

/// 順番どおりに並べた、`shifted` の答え。
fn in_order(n: usize) -> Vec<Pair> {
    (0..n - 1).map(|i| Pair::Both(i, i)).chain([Pair::Old(n - 1)]).collect()
}

#[test]
fn too_many_lines_are_paired_in_order() {
    let n = MAX_PAIRING_CELLS.isqrt() + 2;
    assert_eq!(shifted(n, 40), in_order(n));
}

/// 行の数が少なくても、長すぎて手間の掛かるものは、似た行を探さない。
#[test]
fn long_lines_are_paired_in_order() {
    assert_eq!(shifted(50, 1990), in_order(50));
}
