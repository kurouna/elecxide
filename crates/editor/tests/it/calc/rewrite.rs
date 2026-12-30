use editor::Prefix;
use testkit::Harness;

use super::{ans, killed, notice, over, select_all, with_prefix};

#[track_caller]
fn check(command: &str, before: &str, after: &str, message: &str) {
    let mut h = over(before, command);
    assert_eq!((h.text().as_str(), h.message()), (after, message), "{command}");
    assert!(!h.editor.view().is_mark_active());
    assert_eq!(killed(&h), "");
    assert_eq!(h.keys("C-/").text(), before, "1 回で戻る");
}

#[track_caller]
fn refused(command: &str, text: &str, message: &str) {
    let h = over(text, command);
    assert_eq!((h.text().as_str(), h.message()), (text, message), "{command}");
}

/// 尋ねられたら `typed` と答える。
fn answered(text: &str, command: &str, typed: &str) -> Harness {
    let mut h = over(text, command);
    h.type_text(typed).keys("Enter");
    h
}

#[test]
fn bases_are_rewritten_in_place() {
    for (keys, before, after, message) in [
        (
            "C-x * x",
            "mask = 255, shift = 8;",
            "mask = 0xFF, shift = 0x8;",
            "Converted 2 numbers to hexadecimal",
        ),
        ("C-x * x", "16 32 64", "0x10 0x20 0x40", "Converted 3 numbers to hexadecimal"),
        ("C-x * x", "utf8 1.5 16", "utf8 1.5 0x10", "Converted 1 number to hexadecimal"),
        ("C-x * b", "10", "0b1010", "Converted 1 number to binary"),
        ("C-x * o", "10", "0o12", "Converted 1 number to octal"),
        ("C-x * n", "0xFF", "255", "Converted 1 number to decimal"),
        ("C-x * x", "hello world", "hello world", "Calc: nothing to convert to hexadecimal"),
        ("C-x * x", "a = 255, b = 1.5, utf8", "a = 0xFF, b = 1.5, utf8", "Converted 1 number to hexadecimal"),
        ("C-x * b", "10 0xF", "0b1010 0b1111", "Converted 2 numbers to binary"),
        ("C-x * o", "8", "0o10", "Converted 1 number to octal"),
        ("C-x * n", "0xFF 0b11 7", "255 3 7", "Converted 2 numbers to decimal"),
        (
            "C-x * x",
            "16 9007199254740993",
            "0x10 9007199254740993",
            "Converted 1 number to hexadecimal, 1 skipped",
        ),
        ("C-x * x", "9007199254740993", "9007199254740993", "Calc: 1 number too large to convert"),
        ("C-x * x", "hello", "hello", "Calc: nothing to convert to hexadecimal"),
    ] {
        let mut h = select_all(before);
        h.keys(keys);
        assert_eq!((h.message(), h.text().as_str()), (message, after));
    }
    check(
        "calc-hex-region",
        "幅　１６、高さ　３２（内訳）",
        "幅　0x10、高さ　0x20（内訳）",
        "Converted 2 numbers to hexadecimal",
    );
}

#[test]
fn columns_are_recomputed() {
    check("calc-percentage-region", "1\n3", "25\n75", "Rewrote 2 numbers as percentages");
    check("calc-percentage-region", "1 3", "25 75", "Rewrote 2 numbers as percentages");
    check("calc-percentage-region", "42", "100", "Rewrote 1 number as percentages");
    check("calc-difference-region", "10\n15\n12", "0\n5\n-3", "Rewrote 3 numbers as differences");
    check("calc-difference-region", "5 8", "0 3", "Rewrote 2 numbers as differences");
    check("calc-cumulative-region", "1 2 3 4", "1 3 6 10", "Rewrote 4 numbers as running totals");
    check("calc-normalize-region", "1 2 3", "-1 0 1", "Rewrote 3 numbers as z-scores");
    check("calc-round-region", "1.5 10", "2 10", "Rewrote 2 numbers as rounded numbers");
    check("calc-round-region", "1.4 1.6", "1 2", "Rewrote 2 numbers as rounded numbers");
    check("calc-tsubo-region", "100", "30.25", "Rewrote 1 number as tsubo");
    check("calc-square-meter-region", "30.25", "100", "Rewrote 1 number as square metres");
    check("calc-tsubo-region", "400", "121", "Rewrote 1 number as tsubo");
    check("calc-square-meter-region", "121", "400", "Rewrote 1 number as square metres");
    check(
        "calc-withholding-region",
        "100000\n1100000",
        "10210\n122520",
        "Rewrote 2 numbers as withholding tax",
    );
    check("calc-tax-included-region", "1000", "1100", "Rewrote 1 number as tax-included amounts");
    check(
        "calc-tax-included-region",
        "税別　1000円",
        "税別　1100円",
        "Rewrote 1 number as tax-included amounts",
    );
    check("calc-tax-excluded-region", "1100", "1000", "Rewrote 1 number as tax-excluded amounts");
    check("calc-factorize-region", "360 97", "2^3 * 3^2 * 5 97", "Rewrote 1 number as prime factors");
    check("calc-fraction-region", "0.5 0.25", "1/2 1/4", "Rewrote 2 numbers as fractions");
    check("calc-fraction-region", "0.5 3", "1/2 3", "Rewrote 1 number as fractions, 1 skipped");
}

#[test]
fn columns_that_cannot_be_computed_are_left_alone() {
    refused("calc-difference-region", "42", "Calc: at least two numbers are needed for differences");
    refused("calc-difference-region", "5", "Calc: at least two numbers are needed for differences");
    for text in ["42", "3 3"] {
        let reason = "Calc: every number is the same, so there is no spread to divide by";
        refused("calc-normalize-region", text, reason);
    }
    for text in ["10 -10", "1 -1"] {
        let reason = "Calc: the numbers add up to zero, so there is no share to compute";
        refused("calc-percentage-region", text, reason);
    }
    // 1 つだけの累積和は、もとの数と同じ
    refused("calc-cumulative-region", "42", "Calc: nothing changed (running totals)");
    refused("calc-round-region", "10 20", "Calc: nothing changed (rounded numbers)");
    refused("calc-fraction-region", "3 4", "Calc: 2 numbers could not be written as fractions");
    refused("calc-factorize-region", "1 0", "Calc: 2 numbers could not be written as prime factors");
    refused("calc-factorize-region", "7", "Calc: nothing changed (prime factors)");
}

#[test]
fn the_prefix_gives_the_digits_or_the_rate() {
    for (prefix, command, before, after) in [
        (Prefix::Number(2), "calc-round-region", "3.14159 2.71828", "3.14 2.72"),
        (Prefix::Number(8), "calc-tax-included-region", "1000", "1080"),
        (Prefix::Number(5), "calc-tax-included-region", "1000", "1050"),
        (Prefix::Universal(4), "calc-round-region", "3.14159", "3"),
        (Prefix::Number(16), "calc-round-region", "3.14159", "3.14159"),
        (Prefix::Number(8), "calc-tax-included-region", "100", "108"),
        (Prefix::Number(8), "calc-tax-excluded-region", "108", "100"),
        (Prefix::Number(100), "calc-tax-included-region", "100", "100"),
    ] {
        let mut h = select_all(before);
        with_prefix(&mut h, prefix, command);
        assert_eq!(h.text(), after, "{prefix:?} {command}: {}", h.message());
        assert_eq!(h.editor.prompt(), None);
    }
}

#[test]
fn a_plain_prefix_asks_for_the_tax_rate() {
    let mut h = select_all("100");
    with_prefix(&mut h, Prefix::Universal(4), "calc-tax-included-region");
    assert_eq!(h.editor.prompt(), Some(("Tax rate (%): ", String::new())));
    for rate in ["100", "120"] {
        h.type_text(rate).keys("Enter");
        assert_eq!(h.editor.prompt(), Some(("Tax rate (%): ", rate.to_owned())), "使えない率では閉じない");
        assert_eq!(notice(&h), "the tax rate must be between 0 and 100");
        h.keys("C-a C-k");
    }
    h.type_text("16/2").keys("Enter");
    assert_eq!(h.text(), "108");
}

#[test]
fn a_factor_and_a_modulus_are_expressions() {
    let h = answered("0 10", "calc-scale-region", "1/2");
    assert_eq!((h.text().as_str(), h.message()), ("0 5", "Multiplied 2 numbers by 0.5"));
    let h = answered("0 10", "calc-scale-region", "2");
    assert_eq!((h.text().as_str(), h.message()), ("0 20", "Multiplied 2 numbers by 2"));
    let h = answered("10 20", "calc-scale-region", "1000/3.30578");
    let by = 1000. / 3.30578;
    assert_eq!(h.text(), format!("{} {}", calc::number(10. * by), calc::number(20. * by)));
    let h = answered("10 20", "calc-scale-region", "1");
    assert_eq!((h.text().as_str(), h.message()), ("10 20", "Calc: nothing changed (scaling)"));
    let h = answered("7 -7 9", "calc-mod-region", "3");
    assert_eq!((h.text().as_str(), h.message()), ("1 2 0", "Rewrote 3 numbers as residues mod 3"));
    assert_eq!(answered("17 33", "calc-mod-region", "2^4").text(), "1 1");
    let h = answered("0 7", "calc-mod-region", "3");
    assert_eq!((h.text().as_str(), h.message()), ("0 1", "Rewrote 2 numbers as residues mod 3"));
    let h = answered("0 1 2", "calc-mod-region", "3");
    assert_eq!((h.text().as_str(), h.message()), ("0 1 2", "Calc: nothing changed (residues mod 3)"));
    let h = answered("1.5 7", "calc-mod-region", "3");
    assert_eq!((h.text().as_str(), h.message()), ("1.5 1", "Rewrote 1 number as residues mod 3, 1 skipped"));
    let h = answered("7 8", "calc-mod-region", "1");
    assert!(h.editor.prompt().is_some(), "使えない法では閉じない");
    assert_eq!(notice(&h), "the modulus must be a whole number of 2 or more");
    assert_eq!(h.text(), "7 8");
    for command in ["calc-scale-region", "calc-mod-region"] {
        let h = answered("0 10", command, "1 +");
        assert_eq!((notice(&h).as_str(), h.text().as_str()), ("Unexpected end of expression", "0 10"));
    }
}

#[test]
fn a_number_too_large_to_write_is_kept() {
    let h = answered("1e308 2", "calc-scale-region", "10");
    assert_eq!((h.text().as_str(), h.message()), ("1e308 20", "Multiplied 1 number by 10, 1 skipped"));
}

#[test]
fn quitting_the_question_changes_nothing() {
    for command in ["calc-scale-region", "calc-mod-region"] {
        let mut h = over("10 20", command);
        assert_eq!(h.type_text("3").keys("C-g").message(), "Quit");
        assert_eq!(h.text(), "10 20");
    }
}

#[test]
fn rewriting_leaves_the_last_answer() {
    let mut h = select_all("1 3");
    h.execute("calc", &["42"]).command("calc-percentage-region").keys("C-x h C-x * x");
    assert_eq!((h.text().as_str(), ans(&mut h).as_str()), ("0x19 0x4B", "42"));
    h.keys("C-x h").command("calc-difference-region");
    assert_eq!(ans(&mut h), "42");
}

#[test]
fn the_other_pane_stays_where_it_was() {
    let mut h = Harness::new("¦1\n2\n3\n| tail");
    h.keys("C-x 3 C-x o");
    h.editor.select(None, 8, &mut h.host);
    h.keys("C-x o").command("calc-tsubo-region").keys("C-x o");
    assert!(h.state().ends_with("\n t|ail"), "{}", h.state());
}
