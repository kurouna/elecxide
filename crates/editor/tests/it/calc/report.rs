use editor::Prefix;

use super::{ans, killed, over, rectangle, select_all, with_prefix};

#[track_caller]
fn check(command: &str, text: &str, message: &str) {
    let h = over(text, command);
    assert_eq!((h.message(), h.text().as_str()), (message, text));
}

#[test]
fn prices_and_loans() {
    check("calc-return-region", "100\n110\n121", "Return: 21% over 2 periods (10% per period)");
    check("calc-return-region", "1000 1080 1035 1150", "Return: 15% over 3 periods (4.769% per period)");
    check("calc-return-region", "1000000 1000001", "Return: 0.0001% over 1 period (0.0001% per period)");
    check("calc-return-region", "100 110", "Return: 10% over 1 period (10% per period)");
    check("calc-return-region", "1000\n1080\n1035\n1150", "Return: 15% over 3 periods (4.769% per period)");
    check("calc-return-region", "100", "Calc: at least two prices are needed");
    check("calc-volatility-region", "100 110 121", "Volatility: 0% per period");
    check("calc-volatility-region", "100", "Calc: at least two prices are needed");
    check("calc-volatility-region", "100 110", "Calc: at least three prices are needed for a volatility");
    check("calc-drawdown-region", "100\n120\n60\n80", "Max drawdown: 50% (120 at #2 to 60 at #3)");
    check("calc-drawdown-region", "100\n120\n60", "Max drawdown: 50% (120 at #2 to 60 at #3)");
    check("calc-drawdown-region", "100 50", "Max drawdown: 50% (100 at #1 to 50 at #2)");
    check("calc-drawdown-region", "100", "Calc: at least two prices are needed");
    for text in ["1200000 0 10", "1200000 0 10 99"] {
        check(
            "calc-loan-region",
            text,
            "Loan: 10,000 per month over 120 months (total 1,200,000, interest 0)",
        );
    }
    check(
        "calc-loan-region",
        "30000000 1.0 35 99",
        "Loan: 84,686 per month over 420 months (total 35,568,120, interest 5,568,120)",
    );
    for text in ["30000000", "30000000 1.0"] {
        let reason = "Calc: select a principal, an annual rate in percent and a term in years";
        check("calc-loan-region", text, reason);
    }
    check("calc-loan-region", "0 1.0 35", "Calc: the principal must be greater than zero");
}

#[test]
fn divisors_sequences_and_manuscripts() {
    check("calc-gcd-region", "12 18 30", "GCD: 6 (3 numbers)");
    check("calc-gcd-region", "1.5 2", "Calc: every number must be a whole number");
    check("calc-gcd-region", "42", "GCD: 42 (1 number)");
    check("calc-lcm-region", "4 6", "LCM: 12 (2 numbers)");
    check("calc-lcm-region", "42", "LCM: 42 (1 number)");
    check("calc-lcm-region", "1.5 2", "Calc: every number must be a whole number");
    check("calc-sequence-region", "1", "Calc: at least three numbers are needed to guess a sequence");
    check("calc-sequence-region", "2 5 8", "Sequence: arithmetic (difference 3), next 11");
    check("calc-sequence-region", "2 5 8 11", "Sequence: arithmetic (difference 3), next 14");
    check("calc-sequence-region", "2 6 18 54", "Sequence: geometric (ratio 3), next 162");
    check("calc-sequence-region", "7 7 7", "Sequence: constant (every term is the same), next 7");
    check("calc-sequence-region", "1 4 9 16 25", "Sequence: polynomial (degree 2), next 36");
    check("calc-sequence-region", "1 1 2 3 5 8", "Calc: the numbers do not follow a simple pattern");
    check(
        "calc-manuscript-region",
        &"あ".repeat(800),
        "Manuscript: 800 chars, 2 sheets of 400, 1 paragraph, about 2 min to read (japanese)",
    );
    check(
        "calc-manuscript-region",
        &"あ".repeat(200),
        "Manuscript: 200 chars, 1 sheet of 400, 1 paragraph, about 1 min to read (japanese)",
    );
}

#[test]
fn a_report_is_killed_kept_and_inserted() {
    for (command, text, answer) in [
        ("calc-return-region", "100 110 121 ", "0.21"),
        ("calc-volatility-region", "100 110 99 ", "0.141421356237"),
        ("calc-drawdown-region", "100 50 80 ", "0.5"),
        ("calc-loan-region", "1200 0 1 ", "100"),
        ("calc-gcd-region", "12 18 ", "6"),
        ("calc-lcm-region", "4 6 ", "12"),
        ("calc-sequence-region", "2 4 6 ", "8"),
        ("calc-manuscript-region", "abcde ", "5"),
    ] {
        let mut h = select_all(text);
        with_prefix(&mut h, Prefix::Universal(4), command);
        assert_eq!((h.text(), killed(&h)), (format!("{text}{answer}"), answer));
        assert_eq!(ans(&mut h), answer, "{command}");
    }
    // 間に何も足さないので、離したければ空白まで選ぶ
    let mut h = select_all("12 18");
    with_prefix(&mut h, Prefix::Universal(4), "calc-gcd-region");
    assert_eq!(h.text(), "12 186");
}

#[test]
fn a_rectangle_is_read_as_a_column() {
    let mut h = rectangle("aaa 12\nbbb 18");
    assert_eq!(h.command("calc-gcd-region").message(), "GCD: 6 (2 numbers)");
}
