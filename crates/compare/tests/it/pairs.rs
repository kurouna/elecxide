use compare::{Options, Pair, hunks, pairs};
use constants::compare::{MAX_LINE_CHARS, MAX_PAIRING_CELLS};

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

#[test]
fn many_lines_are_paired_in_order() {
    let n = MAX_PAIRING_CELLS.isqrt() + 1;
    let of = |c: char, n: usize| (0..n).map(|i| format!("{c}{i}")).collect::<Vec<_>>();
    let (a, b) = (of('a', n), of('b', n + 2));
    let a: Vec<_> = a.iter().map(String::as_str).collect();
    let b: Vec<_> = b.iter().map(String::as_str).collect();
    let mut expected: Vec<_> = (0..n).map(|i| Pair::Both(i, i)).collect();
    expected.extend([Pair::New(n), Pair::New(n + 1)]);
    assert_eq!(pairs(&a, &b, &hunk(0..n, 0..n + 2)), expected);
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

#[test]
fn lines_that_are_too_long_are_not_paired() {
    let line = "あ".repeat(MAX_LINE_CHARS);
    assert!(is_pair(&line, &line));
    assert!(!is_pair(&(line.clone() + "あ"), &line));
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

/// 行の数が少なくても、長すぎて手間の掛かるものは、似た行を探さない。
#[test]
fn long_lines_are_paired_in_order() {
    let mut expected: Vec<_> = (0..49).map(|i| Pair::Both(i, i)).collect();
    expected.push(Pair::Old(49));
    assert_eq!(shifted(50, 1990), expected);
}
