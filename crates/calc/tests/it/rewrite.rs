//! 元: elecxzy `utils/calc/transform.test.ts`。

use calc::{
    cumulative, differences, numbers, percentages, recompute, residues, rounded, scaled, square_meters,
    tax_excluded, tax_included, tsubo, withholding, z_scores,
};
use proptest::prelude::*;

use crate::{all, apply, assert_close};

/// 数だけを書き直した本文。
#[track_caller]
fn rewritten(text: &str, column: impl Fn(&[f64]) -> calc::Column) -> String {
    let found = numbers(text);
    let values: Vec<_> = found.iter().map(|n| n.value).collect();
    apply(text, &recompute(text, &found, &column(&values).expect("column")).edits)
}

#[test]
fn percentages_are_shares_of_the_total() {
    assert_eq!(all(percentages(&[25., 25., 50.])), [25., 25., 50.]);
    assert_eq!(all(percentages(&[1., 3.])), [25., 75.]);
    assert_eq!(all(percentages(&[-10., 30.])), [-50., 150.]);
    assert_eq!(all(percentages(&[42.])), [100.]);
    assert_eq!(rewritten("A 1 / B 3", percentages), "A 25 / B 75");
    let zero = "the numbers add up to zero, so there is no share to compute";
    assert_eq!(percentages(&[10., -10.]), Err(zero.into()));
    assert_eq!(percentages(&[]), Err("no numbers to transform".into()));
}

#[test]
fn differences_keep_the_length_of_the_column() {
    assert_eq!(all(differences(&[10., 15., 12.])), [0., 5., -3.]);
    assert_eq!(all(differences(&[5., 8.])), [0., 3.]);
    assert_eq!(differences(&[5.]), Err("at least two numbers are needed for differences".into()));
}

#[test]
fn running_totals_start_from_the_first() {
    assert_eq!(all(cumulative(&[1., 2., 3., 4.])), [1., 3., 6., 10.]);
    assert_eq!(all(cumulative(&[5.])), [5.]);
    assert_eq!(cumulative(&[]), Err("no numbers to transform".into()));
    // 途中で溢れると、その後のどの合計も正しくない
    assert_eq!(cumulative(&[2., 1e308, 1e308, 5.]), Err("the numbers are too large".into()));
}

#[test]
fn z_scores_have_mean_zero_and_deviation_one() {
    let z = all(z_scores(&[2., 4., 4., 4., 5., 5., 7., 9.]));
    let stats = calc::Statistics::of(&z).expect("numbers");
    assert_close(stats.mean, 0., 1e-12);
    assert_close(stats.stdev, 1., 1e-12);
    assert_eq!(all(z_scores(&[1., 3.])), [-0.7071067811865475, 0.7071067811865475]);
    for scale in [1e-200, 1e200] {
        let z = all(z_scores(&[scale, 2. * scale, 3. * scale]));
        [(z[0], -1.), (z[1], 0.), (z[2], 1.)].iter().for_each(|(z, want)| assert_close(*z, *want, 1e-12));
    }
    let same = "every number is the same, so there is no spread to divide by";
    assert_eq!(z_scores(&[3., 3., 3.]), Err(same.into()));
    assert_eq!(z_scores(&[42.]), Err(same.into()));
}

#[test]
fn rounding_takes_the_number_of_digits() {
    assert_eq!(all(rounded(&[1.4, 1.5, -1.5], 0)), [1., 2., -1.]);
    assert_eq!(rewritten("3.14159, 2.71828", |v| rounded(v, 2)), "3.14, 2.72");
    assert_eq!(rewritten("10 20", |v| rounded(v, 0)), "10 20");
    // 足してから切り捨てると 1 になる、半分の直前の数
    assert_eq!(all(rounded(&[0.499_999_999_999_999_94], 0)), [0.]);
    for digits in [-1, 16, i64::MAX] {
        assert_eq!(rounded(&[1.], digits), Err("digits must be between 0 and 15".into()));
    }
}

#[test]
fn residues_are_never_negative() {
    assert_eq!(all(residues(&[0., 1., 2., 3., 4., 5.], 3.)), [0., 1., 2., 0., 1., 2.]);
    assert_eq!(all(residues(&[-7., -3., -1., 0., 5.], 3.)), [2., 0., 2., 0., 2.]);
    assert_eq!(residues(&[1.5, 7.], 3.), Ok(vec![None, Some(1.)]));
    // 2^53 からは隣の整数と区別できないので、余りも決まらない
    let edge = [9_007_199_254_740_991., 9_007_199_254_740_992., -9_007_199_254_740_992., 1e300];
    assert_eq!(residues(&edge, 7.), Ok(vec![Some(3.), None, None, None]));
    for modulus in [1., 0., 2.5, -3., 1e300, f64::NAN] {
        assert_eq!(residues(&[1.], modulus), Err("the modulus must be a whole number of 2 or more".into()));
    }
}

#[test]
fn areas_convert_at_400_to_121() {
    assert_eq!(all(tsubo(&[400.])), [121.]);
    assert_close(all(square_meters(&[1.]))[0], 3.305_785, 1e-6);
    assert_close(all(tsubo(&[3.305_785]))[0], 1., 1e-6);
    assert_eq!(all(scaled(&[2., 4.], 2.5)), [5., 10.]);
    assert_eq!(all(scaled(&[3., -3.], -1.)), [-3., 3.]);
}

#[test]
fn tax_drops_the_fraction() {
    assert_eq!(all(tax_included(&[100., 1080., 999.], 10.)), [110., 1188., 1098.]);
    assert_eq!(all(tax_included(&[100.], 8.)), [108.]);
    assert_eq!(all(tax_included(&[123.], 0.)), [123.]);
    assert_eq!(all(tax_excluded(&[108.], 8.)), [100.]);
    assert_eq!(all(tax_excluded(&[110., 1188., 1e8], 10.)), [100., 1080., 90_909_090.]);
    for rate in [-1., 100., f64::NAN] {
        assert_eq!(tax_included(&[1.], rate), Err("the tax rate must be between 0 and 100".into()));
        assert_eq!(tax_excluded(&[1.], rate), Err("the tax rate must be between 0 and 100".into()));
    }
}

#[test]
fn an_error_of_the_last_bit_does_not_lose_a_whole_yen() {
    assert_eq!(all(tax_excluded(&[37.8], 8.)), [35.]);
    // 本物の端数は、額が大きくても切り捨てる
    assert_eq!(all(tax_included(&[999_999_999_999.], 10.)), [1_099_999_999_998.]);
    assert_eq!(all(tax_excluded(&[-108.], 8.)), [-100.]);
    // 率を整数で掛けた答えと、いつも同じ
    for yen in 1..20_000u32 {
        let v = f64::from(yen);
        assert_eq!(all(tax_included(&[v], 8.)), [f64::from(yen * 108 / 100)], "{yen}");
        assert_eq!(all(tax_excluded(&[v], 8.)), [f64::from(yen * 100 / 108)], "{yen}");
        assert_eq!(all(withholding(&[v * 50.])), [f64::from(yen * 1021 / 200)], "{yen}");
    }
}

#[test]
fn withholding_doubles_above_one_million() {
    for (fee, tax) in [
        (100_000., 10_210.),
        (1_000_000., 102_100.),
        (1_000_001., 102_100.),
        (1_100_000., 102_100. + 20_420.),
        (2_000_000., 102_100. + 204_200.),
        (0., 0.),
        (-500., 0.),
    ] {
        assert_eq!(all(withholding(&[fee])), [tax], "{fee}");
    }
}

fn whole(range: std::ops::Range<i32>) -> impl Strategy<Value = f64> {
    range.prop_map(f64::from)
}

proptest! {
    #[test]
    fn shares_add_up_to_a_hundred(values in prop::collection::vec(whole(1..100_000), 1..30)) {
        assert_close(all(percentages(&values)).iter().sum(), 100., 1e-6);
    }

    #[test]
    fn differences_undo_running_totals(values in prop::collection::vec(whole(-999..999), 2..20)) {
        let back = all(differences(&all(cumulative(&values))));
        prop_assert_eq!(&back[1..], &values[1..]);
        prop_assert_eq!(back.iter().sum::<f64>(), values.iter().sum::<f64>() - values[0]);
    }

    #[test]
    fn a_residue_differs_by_a_multiple(value in whole(-1_000_000..1_000_000), modulus in whole(2..1000)) {
        let residue = all(residues(&[value], modulus))[0];
        prop_assert!((0. ..modulus).contains(&residue));
        prop_assert_eq!((value - residue) % modulus, 0.);
    }

    #[test]
    fn taking_tax_off_never_gives_more(amount in whole(1..10_000_000)) {
        let back = all(tax_excluded(&all(tax_included(&[amount], 10.)), 10.))[0];
        prop_assert!(back <= amount && amount - back <= 1.);
    }

    #[test]
    fn a_larger_fee_never_withholds_less(a in whole(0..5_000_000), b in whole(0..5_000_000)) {
        let tax = all(withholding(&[a.min(b), a.max(b)]));
        prop_assert!(tax[0] <= tax[1]);
    }

    #[test]
    fn areas_survive_a_round_trip(area in whole(1..100_000)) {
        assert_close(all(square_meters(&all(tsubo(&[area]))))[0], area, 1e-6);
    }
}

#[test]
fn values_near_the_limit_are_never_replaced_by_wrong_ones() {
    let too_large = || Err("the numbers are too large".into());
    assert_eq!(calc::percentages(&[1e308, 1e308]), too_large());
    let half = 0.5f64.sqrt();
    for (z, want) in all(calc::z_scores(&[-1e307, 1e307])).into_iter().zip([-half, half]) {
        assert_close(z, want, 1e-12);
    }
    assert_eq!(calc::z_scores(&[-1.7e308, 1.7e308]), too_large(), "差がもう表せない");
    assert_eq!(all(calc::rounded(&[1e300, -1e308], 15)), [1e300, -1e308]);
}

/// 2^53 を超える整数は、読んだところで丸まっている。値が変わらないなら、書いてあるとおりに残す。
#[test]
fn a_long_number_is_left_as_it_is_written() {
    let same = |values: &[f64]| Ok(values.iter().copied().map(Some).collect());
    for text in ["card 9999999999999999、id 12345678901234567890", "-9007199254740993", "1700000000123"] {
        assert_eq!(rewritten(text, same), text);
    }
    assert_eq!(rewritten("1700000000123", |v| Ok(vec![Some(v[0] + 1.)])), "1700000000124");
    let found = numbers("9999999999999999 5");
    let done = recompute("9999999999999999 5", &found, &[Some(1e16), Some(6.)]);
    assert_eq!((done.edits, done.skipped), (vec![(17..18, "6".into())], 1));
    for column in [cumulative, |v: &[f64]| rounded(v, 2)] {
        assert_eq!(rewritten("9007199254740993", column), "9007199254740993");
    }
}

proptest! {
    #[test]
    fn whole_numbers_survive_a_change_of_nothing(
        xs in prop::collection::vec(-9_999_999_999_999_999i64..=9_999_999_999_999_999, 1..6),
    ) {
        let text = xs.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ");
        prop_assert_eq!(rewritten(&text, |v| Ok(v.iter().copied().map(Some).collect())), text);
    }
}
