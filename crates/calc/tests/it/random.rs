//! 元: elecxzy `utils/calc/random.test.ts`。

use calc::RandomRange;
use proptest::prelude::*;

#[track_caller]
fn range(input: &str) -> RandomRange {
    RandomRange::parse(input).unwrap_or_else(|e| panic!("{input}: {e}"))
}

#[test]
fn a_range_includes_both_ends() {
    for (input, label) in [
        ("1..100", "1..100"),
        ("6", "1..6"),
        ("-5..5", "-5..5"),
        ("7..7", "7..7"),
        ("1 .. 10", "1..10"),
        ("１..１００", "1..100"),
        ("0.0..1.0", "0.0..1.0"),
        ("0.00..1.00", "0.00..1.00"),
        ("0..1.000", "0.000..1.000"),
        (".5..1.5", "0.5..1.5"),
        (".5..1.50", "0.50..1.50"),
    ] {
        let parsed = range(input);
        assert_eq!(parsed.to_string(), label, "{input}");
        // 見せた範囲を打ち直しても、同じ範囲になる
        assert_eq!(range(label), parsed);
    }
}

#[test]
fn what_is_not_a_range_is_refused() {
    let not_a_range = "give a range like 1..100";
    for (input, reason) in [
        ("10..1", "the range is empty"),
        ("0", "a single number must be 1 or more"),
        ("-3", "a single number must be 1 or more"),
        ("0..99999999999999999999", "the range is too large"),
        ("0.00000000000..1.00000000000", "write at most 10 decimal places"),
        ("", not_a_range),
        ("   ", not_a_range),
        ("abc", not_a_range),
        ("1..2..3", not_a_range),
        ("1..", not_a_range),
        ("..9", not_a_range),
        ("1...2", not_a_range),
        ("1...", not_a_range),
        ("1..1e5", not_a_range),
        ("1.5", not_a_range),
    ] {
        assert_eq!(RandomRange::parse(input), Err(reason.into()), "{input}");
    }
}

#[test]
fn the_same_seed_draws_the_same_numbers() {
    let die = range("6");
    assert_eq!(die.draw(20, 7), die.draw(20, 7));
    assert_ne!(die.draw(20, 7), die.draw(20, 8));
    assert_eq!(die.draw(0, 7), Vec::<String>::new());
}

#[test]
fn every_face_of_a_die_comes_up_about_as_often() {
    let mut counts = [0; 6];
    for face in range("6").draw(6000, 1) {
        counts[face.parse::<usize>().expect("range") - 1] += 1;
    }
    assert!(counts.iter().all(|n| (850..1150).contains(n)), "{counts:?}");
}

#[test]
fn both_ends_come_up_and_decimals_keep_their_places() {
    for (input, low, high) in
        [("1..100", "1", "100"), ("-5..5", "-5", "5"), ("0..9", "0", "9"), ("0.0..1.0", "0.0", "1.0")]
    {
        let drawn = range(input).draw(3000, 1);
        assert!(drawn.iter().any(|v| v == low) && drawn.iter().any(|v| v == high), "{input}");
    }
    assert_eq!(range("0.00..1.00").draw(1, 1)[0].len(), 4);
    assert_eq!(range("1..6").draw(1000, 1).len(), 1000);
}

#[test]
fn a_decimal_never_reads_as_minus_zero() {
    assert!(range("-0.4..0.4").draw(500, 3).iter().all(|v| v != "-0.0"));
    assert!(range("-0.1..0.0").draw(500, 3).iter().any(|v| v == "-0.1"));
}

proptest! {
    #[test]
    fn draws_stay_inside_the_range(
        min in -1000i64..1000,
        width in 0i64..2000,
        decimals in 0usize..5,
        seed: u64,
    ) {
        let (min, max) = (min as f64 / 10., (min + width) as f64 / 10.);
        let range = range(&format!("{min:.decimals$}..{max:.decimals$}"));
        let label = range.to_string();
        let (low, high) = label.split_once("..").expect("range");
        let (low, high): (f64, f64) = (low.parse().expect("range"), high.parse().expect("range"));
        for drawn in range.draw(20, seed) {
            let value: f64 = drawn.parse().expect("range");
            prop_assert!((low..=high).contains(&value), "{drawn} は {label} の外");
            prop_assert_eq!(drawn.split_once('.').map_or(0, |(_, f)| f.len()), decimals);
        }
    }
}

#[test]
fn a_range_as_wide_as_the_limit_stays_finite() {
    let nines = "9".repeat(308);
    let range = RandomRange::parse(&format!("-{nines}.0..{nines}.0")).expect("range");
    let drawn = range.draw(100, 1);
    assert!(drawn.iter().all(|n| n.parse::<f64>().is_ok_and(f64::is_finite)), "{drawn:?}");
    assert!(drawn.iter().any(|n| n.starts_with('-')) && drawn.iter().any(|n| !n.starts_with('-')));
}
