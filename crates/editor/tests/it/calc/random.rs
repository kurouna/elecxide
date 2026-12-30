use editor::Prefix;
use testkit::Harness;

use super::{ans, killed, notice, rectangle, with_prefix};

const TOO_MANY: &str = "Calc: choose between 1 and 1,000 numbers";

#[test]
fn a_number_from_the_range_is_inserted() {
    let mut h = Harness::new("a| b");
    h.command("calc-random");
    assert_eq!(h.editor.prompt(), Some(("Random range: ", "1..100".to_owned())));
    h.keys("C-a C-k").type_text("7..7").keys("Enter");
    assert_eq!((h.state().as_str(), h.message()), ("a7| b", "Random: 7 (7..7)"));
    assert_eq!((ans(&mut h).as_str(), h.keys("C-/").text().as_str()), ("7", "a b"));
    // 次は、前の範囲から始まる
    h.command("calc-random");
    assert_eq!(h.editor.prompt(), Some(("Random range: ", "7..7".to_owned())));
}

#[test]
fn the_answer_can_be_used_in_the_next_calculation() {
    let mut h = Harness::new("roll: |");
    assert_eq!(h.execute("calc-random", &["5..5"]).text(), "roll: 5");
    assert_eq!(h.execute("calc", &["ans+1"]).message(), "ans+1 = 6");
    assert!(h.execute("calc-random", &["6"]).message().ends_with(" (1..6)"), "{}", h.message());
    assert!(
        h.execute("calc-random", &["0.00..1.00"]).message().ends_with(" (0.00..1.00)"),
        "{}",
        h.message()
    );
    h.command("calc-random").keys("C-a C-k").type_text("20..30").keys("Enter").command("calc-random");
    assert_eq!(h.editor.prompt(), Some(("Random range: ", "20..30".to_owned())));
    assert_eq!(h.keys("C-g").message(), "Quit");
}

#[test]
fn drawing_kills_nothing_and_respects_a_read_only_buffer() {
    let mut h = Harness::new("¦sentinel|");
    h.keys("C-w").execute("calc-random", &["7..7"]);
    assert_eq!((h.text().as_str(), killed(&h)), ("7", "sentinel"));
    h.command("read-only-mode");
    assert_eq!(h.command("calc-random").message(), "Buffer is read-only");
    assert_eq!((h.editor.prompt(), h.text().as_str()), (None, "7"));
}

#[test]
fn the_seed_comes_from_outside() {
    let drawn = |seed| {
        let mut h = Harness::new("|");
        h.host.seed = seed;
        h.execute("calc-random", &["0.00..1000.00"]).text()
    };
    assert_eq!(drawn(1), drawn(1));
    assert_ne!(drawn(1), drawn(2));
}

#[test]
fn a_count_inserts_one_number_on_each_line() {
    let mut h = Harness::new("|");
    with_prefix(&mut h, Prefix::Number(4), "calc-random");
    h.keys("C-a C-k").type_text("-6..6").keys("Enter");
    assert_eq!(h.message(), "Inserted 4 random numbers (-6..6)");
    // キルリングには、問いから消した文字だけがある
    assert_eq!((h.text().lines().count(), killed(&h)), (4, "1..100"));
    // 書いた列は、そのまま集計できる
    h.keys("C-x h").command("calc-count-region");
    assert_eq!(h.message(), "Count: 4");
    assert_eq!(h.keys("C-/").text(), "");
    for (count, range, message) in
        [(1, "5..5", "Random: 5 (5..5)"), (3, "1..10", "Inserted 3 random numbers (1..10)")]
    {
        let mut h = Harness::new("|");
        with_prefix(&mut h, Prefix::Number(count), "calc-random");
        h.keys("C-a C-k").type_text(range).keys("Enter");
        assert_eq!(h.message(), message);
    }
}

#[test]
fn many_numbers_leave_the_last_answer() {
    let mut h = Harness::new("|");
    h.execute("calc", &["3+4"]);
    with_prefix(&mut h, Prefix::Number(2), "calc-random");
    h.keys("C-a C-k").type_text("5..5").keys("Enter");
    assert_eq!(h.execute("calc", &["ans"]).message(), "ans = 7");
}

#[test]
fn a_bad_count_is_refused_before_asking() {
    for prefix in [0, -3, 1001].map(Prefix::Number) {
        let mut h = Harness::new("|");
        with_prefix(&mut h, prefix, "calc-random");
        assert_eq!((h.editor.prompt(), h.message(), h.text().as_str()), (None, TOO_MANY, ""));
    }
    let mut h = Harness::new("|");
    with_prefix(&mut h, Prefix::Number(1000), "calc-random");
    h.keys("C-a C-k").type_text("1..10").keys("Enter");
    assert_eq!((h.text().lines().count(), h.message()), (1000, "Inserted 1,000 random numbers (1..10)"));
    // C-u だけなら 1 つ
    let mut h = Harness::new("|");
    with_prefix(&mut h, Prefix::Universal(4), "calc-random");
    assert_eq!(h.keys("Enter").text().lines().count(), 1);
}

#[test]
fn the_selection_is_replaced_but_a_rectangle_is_not() {
    let mut h = Harness::new("id = ¦???|");
    assert_eq!(h.execute("calc-random", &["7..7"]).state(), "id = 7|");
    let mut h = rectangle("aaa ab\nbbb cd");
    assert_eq!(h.execute("calc-random", &["7..7"]).text(), "aaa ab\nbbb cd7");
}

#[test]
fn a_bad_range_stays_open_with_the_reason() {
    let mut h = Harness::new("|");
    for (typed, reason) in [
        ("abc", "give a range like 1..100"),
        ("1..", "give a range like 1..100"),
        ("10..1", "the range is empty"),
        (" ", "give a range like 1..100"),
    ] {
        h.command("calc-random").keys("C-a C-k").type_text(typed).keys("Enter");
        assert_eq!(notice(&h), reason, "{typed}");
        h.keys("C-g");
    }
    assert_eq!(h.text(), "");
}
