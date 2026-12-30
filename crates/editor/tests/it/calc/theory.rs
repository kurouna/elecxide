use editor::Prefix;

use super::{ans, killed, over, select_all, with_prefix};

#[track_caller]
fn check(command: &str, text: &str, message: &str) {
    let h = over(text, command);
    assert_eq!((h.message(), h.text().as_str()), (message, text));
}

#[test]
fn fractions_are_added_exactly() {
    check("calc-exact-region", "1/2\n1/3\n1/6", "Exact sum: 1 (3 numbers)");
    check("calc-exact-region", "0.1 0.2", "Exact sum: 3/10 (2 numbers, about 0.3)");
    let harmonic: Vec<_> = (1..=10).map(|n| format!("1/{n}")).collect();
    check(
        "calc-exact-region",
        &harmonic.join("\n"),
        "Exact sum: 7381/2520 (10 numbers, about 2.92896825397)",
    );
    check("calc-exact-region", "売上 3百万円、経費 5千円", "Exact sum: 3005000 (2 numbers)");
    check("calc-exact-region", "1e99999", "Calc: a number is too long to add exactly");
    check("calc-exact-region", "1/2", "Exact sum: 1/2 (1 number, about 0.5)");
    check("calc-exact-region", &"1".repeat(10_001), "Calc: a number is too long to add exactly");
}

#[test]
fn a_decimal_is_recognized() {
    check("calc-identify-region", "0.7853981634 99", "0.7853981634 = pi/4");
    check("calc-identify-region", "1.6180339887", "1.6180339887 = phi");
    check("calc-identify-region", "0.5 999", "0.5 = 1/2");
    for (text, form) in [("1.644934067", "pi^2/6"), ("1.414213562 99 100", "sqrt(2)")] {
        assert!(over(text, "calc-identify-region").message().contains(form), "{text}");
    }
    check("calc-identify-region", "0.123456789", "Calc: no closed form found for 0.123456789");
    check("calc-continued-fraction-region", "0.5", "0.5 = [0; 2] (best 1/2)");
    let h = over("3.14159265359", "calc-continued-fraction-region");
    assert!(h.message().starts_with("3.14159265359 = [3; 7, 15, 1, 292, "), "{}", h.message());
}

#[test]
fn pairs_of_whole_numbers() {
    for text in ["240 46", "240 46 99"] {
        check("calc-bezout-region", text, "gcd(240, 46) = 2 = 240 * -9 + 46 * 47");
    }
    for text in ["5 2", "5 2 99"] {
        check("calc-binomial-region", text, "C(5, 2) = 10");
    }
    check(
        "calc-bezout-region",
        "17 3120",
        "gcd(17, 3120) = 1 = 17 * -367 + 3120 * 2, inverse of 17 mod 3120 is 2753",
    );
    check("calc-bezout-region", "1.5 2", "Calc: both numbers must be whole numbers");
    check("calc-bezout-region", "240", "Calc: select two whole numbers");
    check("calc-binomial-region", "100 50", "C(100, 50) = 100891344545564193334812497256");
    check("calc-binomial-region", "5 6", "Calc: the lower number must not exceed the upper one");
    check("calc-binomial-region", "5", "Calc: select two whole numbers");
}

#[test]
fn what_is_written_and_what_becomes_ans_can_differ() {
    for (command, text, written, answer) in [
        ("calc-exact-region", "1/2 1/4 ", "3/4", "0.75"),
        ("calc-exact-region", "1/2 1/3 ", "5/6", "0.833333333333"),
        ("calc-exact-region", "1/3 1/3 ", "2/3", "0.666666666667"),
        ("calc-identify-region", "1.644934067 ", "pi^2/6", "1.644934067"),
        ("calc-continued-fraction-region", "0.5 ", "[0; 2]", "0.5"),
        ("calc-bezout-region", "12 18 ", "6", "6"),
        // 桁の多い答えは、丸めて残さない
        ("calc-binomial-region", "5 2 ", "10", "42"),
    ] {
        let mut h = select_all(text);
        h.execute("calc", &["42"]);
        with_prefix(&mut h, Prefix::Universal(4), command);
        assert_eq!((h.text(), killed(&h)), (format!("{text}{written}"), written));
        assert_eq!(ans(&mut h), answer, "{command}");
    }
}

#[test]
fn the_number_theory_list_opens_beside_the_text() {
    let mut h = over("12 28 97", "calc-number-theory-region");
    assert_eq!((h.message(), h.frame().windows.len()), ("Number theory: 3 numbers", 2));
    let list = h.editor.buffers().find(|(_, b)| b.name == "*Calc Number Theory*").expect("list").1;
    let text = list.text().to_string();
    assert!(list.read_only && text.contains("2^2 * 7") && text.contains("prime deficient"), "{text}");
    assert_eq!((h.text().as_str(), killed(&h)), ("12 28 97", ""));
    assert_eq!(ans(&mut h), "");
    let mut h = select_all("12 ");
    with_prefix(&mut h, Prefix::Universal(4), "calc-number-theory-region");
    assert!(h.text().contains("abundant"));
    assert_eq!(h.frame().windows.len(), 1);
}
