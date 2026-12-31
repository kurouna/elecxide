//! 元: elecxzy `utils/calc/format.test.ts`。

use calc::{counted, describe, grouped, number, percent, plain};

#[test]
fn numbers_with_a_fraction_show_twelve_digits_without_noise() {
    for (value, expected) in [
        (0.1 + 0.2, "0.3"),
        (42., "42"),
        (-1.5, "-1.5"),
        (-0., "0"),
        (1e20, "100000000000000000000"),
        (1e21, "1e+21"),
        (1.5e300, "1.5e+300"),
        (0.000_001, "0.000001"),
        (1e-7, "1e-7"),
        (-1.25e-9, "-1.25e-9"),
        (f64::INFINITY, "Infinity"),
        (f64::NAN, "NaN"),
        // ちょうど半分は、0 から遠い方へ
        (1_234_567_890.125, "1234567890.13"),
        (-1_234_567_890.125, "-1234567890.13"),
        (999_999_999_999.5, "1000000000000"),
        // 整数に誤差は無い。ミリ秒の時刻やバイト数を、別の数にしない
        (1_234_567_890_123., "1234567890123"),
        (-1_099_511_627_776., "-1099511627776"),
        (9_007_199_254_740_991., "9007199254740991"),
    ] {
        assert_eq!(number(value), expected, "{value:e}");
    }
    assert_eq!(plain(0.1 + 0.2), "0.30000000000000004");
}

#[test]
fn only_the_integer_part_is_grouped() {
    for (value, expected) in [
        (1_234_567., "1,234,567"),
        (-1234.5, "-1,234.5"),
        (1234.5678, "1,234.5678"),
        (999., "999"),
        (-100., "-100"),
        (-0., "0"),
        (1e21, "1e+21"),
    ] {
        assert_eq!(grouped(value), expected);
    }
}

#[test]
fn whole_answers_come_with_other_bases() {
    for (value, expected) in [
        (255., "255 (0xFF, 0b11111111)"),
        (-255., "-255 (-0xFF, -0b11111111)"),
        (7., "7"),
        (12.5, "12.5"),
        (0., "0"),
        (-0., "0"),
        (3.5, "3.5"),
        (8_589_934_592., "8589934592 (0x200000000)"),
        (1_099_511_627_776., "1099511627776 (0x10000000000)"),
        (1e300, "1e+300"),
    ] {
        assert_eq!(describe(value), expected);
    }
}

#[test]
fn counts_agree_with_their_noun() {
    assert_eq!(counted(1, "number"), "1 number");
    assert_eq!(counted(0, "number"), "0 numbers");
    assert_eq!(counted(2, "number"), "2 numbers");
    assert_eq!(counted(1200, "number"), "1,200 numbers");
    assert_eq!(counted(1, "period"), "1 period");
    assert_eq!(counted(420, "month"), "420 months");
    assert_eq!(counted(1, "sheet"), "1 sheet");
}

#[test]
fn ratios_show_four_digits() {
    assert_eq!(percent(0.047_689_55), "4.769%");
    assert_eq!(percent(0.000_001), "0.0001%");
}
