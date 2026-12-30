//! 元: elecxzy `utils/calc/numbertheory.test.ts` の一覧。

use calc::number_theory;

#[test]
fn every_number_has_a_row_in_line_with_the_others() {
    let report = number_theory(&[6., 97., 8128.]);
    let expected = "   n  factorization   τ      σ     φ   μ  notes
   6  2 * 3           4     12     2   1  perfect
  97  97              2     98    96  -1  prime deficient
8128  2^6 * 127      14  16256  4032   0  perfect
";
    assert_eq!(report, expected);
}

#[test]
fn numbers_without_these_values_keep_their_row_with_a_reason() {
    let report = number_theory(&[1., -5., 1.5, 4_398_046_511_105.]);
    let rows: Vec<_> = report.lines().skip(1).map(str::trim).collect();
    assert_eq!(rows.len(), 4);
    assert!(rows[0].split_whitespace().eq(["1", "-", "1", "1", "1", "1", "deficient"]), "{}", rows[0]);
    assert!(rows[1].ends_with("(not a positive whole number)"));
    assert!(rows[2].ends_with("(only whole numbers can be factorized)"));
    assert!(rows[3].ends_with("(the number is too large to factorize here)"));
}

#[test]
fn a_long_list_is_built() {
    let values: Vec<_> = (0..150_000).map(|i| f64::from(i % 97 + 1)).collect();
    assert_eq!(number_theory(&values).lines().count(), values.len() + 1);
}
