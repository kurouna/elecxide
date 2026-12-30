use testkit::{Harness, check};

use super::{NOT_RECTANGULAR, ans, killed, notice, rectangle};

#[test]
fn an_expression_is_asked_for_and_answered() {
    let mut h = Harness::new("|");
    h.keys("C-x * q");
    assert_eq!(h.editor.prompt(), Some(("Calc: ", String::new())));
    h.type_text("12*34").keys("Enter");
    assert_eq!(h.message(), "12*34 = 408 (0x198, 0b110011000)");
    assert_eq!((h.text().as_str(), killed(&h)), ("", "408"));
    assert_eq!(h.host.clipboard.as_deref(), Some("408"));
    assert_eq!(killed(h.execute("calc", &["0.1+0.2"])), "0.3");
    h.execute("calc", &["1,000 + 2,310"]);
    assert!(h.message().starts_with("1,000 + 2,310 = 3310 "), "{}", h.message());
    h.execute("calc", &[" 1,234,567 * 2 "]);
    assert!(h.message().starts_with("1,234,567 * 2 = 2469134"), "{}", h.message());
}

#[test]
fn a_wrong_expression_stays_open_with_the_reason() {
    let mut h = Harness::new("|");
    for (typed, reason) in [
        ("1/0", "Division by zero"),
        ("foo", "Unknown name: foo"),
        ("(1+2", "Expected )"),
        ("1+", "Unexpected end of expression"),
        ("1+😀", "Unexpected character: 😀"),
        ("こんにちは", "Unexpected character: こ"),
        ("sqrt(-1)", "Result is not a finite number"),
        (" ", "Empty expression"),
    ] {
        for keys in ["C-x * q", "C-u C-x * q"] {
            h.keys(keys).type_text(typed).keys("Enter");
            assert_eq!(h.editor.prompt(), Some(("Calc: ", typed.to_owned())));
            assert_eq!(notice(&h), reason, "{typed}");
            assert_eq!(h.keys("C-g").message(), "Quit");
        }
    }
    assert_eq!(h.text(), "");
    assert_eq!(killed(&h), "");
    assert_eq!(h.execute("calc", &["1/0"]).message(), "Division by zero");
}

#[test]
fn a_prefix_puts_the_answer_in_the_text() {
    for (before, typed, after) in [
        ("total: |!", "6*7", "total: 42|!"),
        ("x = |", "6*7", "x = 42|"),
        ("x = |", "-1.5*2", "x = -3|"),
        ("x = ¦???|", "6*7", "x = 42|"),
    ] {
        let mut h = Harness::new(before);
        h.keys("C-u C-x * q").type_text(typed).keys("Enter");
        assert_eq!(h.state(), after);
    }
    let mut h = Harness::new("a ¦old| b");
    h.keys("C-u C-x * q").type_text("0-1.5*2").keys("Enter");
    assert_eq!(h.state(), "a -3| b");
    assert_eq!(h.keys("C-/").text(), "a old b");
    // 矩形は 1 つの範囲ではないので、間の文字を消さない
    let mut h = rectangle("aaa 11\nbbb 22");
    h.keys("C-u C-x * q").type_text("6*7").keys("Enter");
    assert_eq!(h.text(), "aaa 11\nbbb 2242");
}

#[test]
fn a_read_only_buffer_is_refused_before_asking() {
    for prefix in ["C-u", "C-u 3", "C-u 0"] {
        let mut h = Harness::new("|");
        h.command("read-only-mode");
        assert_eq!(h.keys(prefix).keys("C-x * q").message(), "Buffer is read-only");
        assert_eq!(h.editor.prompt(), None);
        // 答えを見せるだけなら、書けなくてもよい
        h.keys("C-x * q").type_text("6*7").keys("Enter");
        assert_eq!(h.message(), "6*7 = 42 (0x2A, 0b101010)");
    }
}

#[test]
fn an_expression_in_the_text_becomes_its_value() {
    for (before, after) in [
        ("¦12*3|", "36|"),
        ("¦1,000 + 2,310|", "3310|"),
        ("total = 2 + 3|", "total = 5|"),
        ("total: ¦(1280-64)/3| px", "total: 405.333333333| px"),
        ("total: ¦1,000+2,310| yen", "total: 3310| yen"),
        ("width = 12*4.5|", "width = 54|"),
        ("The result is 3 + 4| here", "The result is 7| here"),
        ("alpha\nbravo\n12*4.5|\ndelta", "alpha\nbravo\n54|\ndelta"),
        ("alpha\nwidth = 12*4.5| px", "alpha\nwidth = 54| px"),
        ("3-10|", "-7|"),
        ("1/3|", "0.333333333333|"),
        ("first\nsecond 6*7|\nthird", "first\nsecond 42|\nthird"),
        ("😀12*2|", "😀24|"),
        ("合計 １＋２| 円", "合計 3| 円"),
        ("¦(1 +\n 2) * 3|", "9|"),
        // 行ごと選んでも、行末の改行は残る
        ("¦  3 - 10\n|next", "  -7|\nnext"),
    ] {
        check(before, "C-x * e", after);
    }
    check("12*4.5|", "C-u C-x * e", "12*4.5 = 54|");
    check("total 2+3|", "C-u C-x * e", "total 2+3 = 5|");
    check("¦2+3|\n", "C-u C-x * e", "2+3 = 5|\n");
}

#[test]
fn replacing_an_expression_is_one_undo_and_no_kill() {
    let mut h = Harness::new("¦12*3|");
    assert_eq!(h.keys("C-x * e").message(), "12*3 = 36 (0x24, 0b100100)");
    assert_eq!((h.editor.view().is_mark_active(), killed(&h)), (false, ""));
    assert_eq!(h.keys("C-/").text(), "12*3");
    let mut h = Harness::new("total: ¦(1280-64)/3| px");
    assert_eq!(h.keys("C-x * e").message(), "(1280-64)/3 = 405.333333333");
    let mut h = Harness::new("¦previous kill|");
    h.keys("C-w").type_text("12*40").keys("C-x * e");
    assert_eq!((h.text().as_str(), killed(&h)), ("480", "previous kill"));
}

#[test]
fn text_without_an_expression_is_left_alone() {
    for (before, reason) in [
        ("hello world|", "Calc: no expression at point"),
        ("😀😀|", "Calc: no expression at point"),
        ("|", "Calc: no expression at point"),
        ("say ¦hello| now", "Calc: Unknown name: hello"),
        ("¦  |", "Calc: Empty expression"),
    ] {
        let mut h = Harness::new(before);
        assert_eq!(h.keys("C-x * e").message(), reason);
        assert_eq!(h.text(), before.replace(['|', '¦'], ""));
    }
    let mut h = rectangle("aaa 1+2\nbbb 3+4");
    assert_eq!(h.keys("C-x * e").message(), NOT_RECTANGULAR);
}

#[test]
fn the_last_answer_is_kept_as_ans() {
    let mut h = Harness::new("20+22|");
    h.keys("C-x * e");
    assert_eq!(ans(&mut h), "42");
    let mut h = Harness::new("x = ¦ans+1| y");
    assert_eq!(h.execute("calc", &["ans"]).message(), "Unknown name: ans");
    h.execute("calc", &["40+2"]).keys("C-x * e");
    assert_eq!((h.text().as_str(), ans(&mut h).as_str()), ("x = 43 y", "43"));
    let mut h = Harness::new("total = ans*2|");
    h.execute("calc", &["40+2"]).keys("C-x * e");
    assert_eq!(h.text(), "total = 84");
    h.execute("calc", &["40+2"]).execute("calc", &["ans*2"]);
    assert_eq!(h.message(), "ans*2 = 84 (0x54, 0b1010100)");
    // 掛ける数や法にも使える
    let mut h = Harness::new("¦10 20|");
    h.execute("calc", &["3"]).command("calc-scale-region").type_text("ans").keys("Enter");
    assert_eq!(h.text(), "30 60");
    let mut h = Harness::new("¦17 33|");
    h.execute("calc", &["4*4"]).command("calc-mod-region").type_text("ans").keys("Enter");
    assert_eq!(h.text(), "1 1");
}
