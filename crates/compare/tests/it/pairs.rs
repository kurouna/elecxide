use compare::{Options, Pair, hunks, pairs};
use constants::compare::MAX_PAIRING_CELLS;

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

#[test]
fn long_lines_are_paired_in_order() {
    let a: Vec<_> = (0..50).map(|i| "a".repeat(1990) + &i.to_string()).collect();
    let b: Vec<_> = a.iter().map(|l| format!("{l}z")).collect();
    let a: Vec<_> = a.iter().map(String::as_str).collect();
    let b: Vec<_> = b.iter().map(String::as_str).collect();
    let expected: Vec<_> = (0..50).map(|i| Pair::Both(i, i)).collect();
    assert_eq!(pairs(&a, &b, &hunk(0..50, 0..50)), expected);
}
