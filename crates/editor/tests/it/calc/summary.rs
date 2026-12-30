use editor::{BufferKind, Prefix};

use super::{ans, killed, over, rectangle, select_all, with_prefix};

#[track_caller]
fn check(text: &str, cases: &[(&str, &str)]) {
    for (command, message) in cases {
        let h = over(text, command);
        assert_eq!(h.message(), *message, "{command}");
        assert_eq!(h.text(), text, "{command}");
    }
}

#[test]
fn every_summary_matches_the_spreadsheet() {
    check(
        "2 4 4 4 5 5 7 9",
        &[
            ("calc-count-region", "Count: 8"),
            ("calc-sum-region", "Sum: 40 (8 numbers, mean 5)"),
            ("calc-average-region", "Mean: 5 (8 numbers)"),
            ("calc-median-region", "Median: 4.5 (8 numbers)"),
            ("calc-min-region", "Min: 2 (8 numbers)"),
            ("calc-max-region", "Max: 9 (8 numbers)"),
            ("calc-variance-region", "Variance: 4.57142857143 (8 numbers)"),
            ("calc-stddev-region", "Std deviation: 2.1380899353 (8 numbers)"),
            ("calc-mode-region", "Mode: 4 (8 numbers)"),
            ("calc-product-region", "Product: 201,600 (8 numbers)"),
        ],
    );
    check(
        "12 15 9 20 4",
        &[
            ("calc-count-region", "Count: 5"),
            ("calc-sum-region", "Sum: 60 (5 numbers, mean 12)"),
            ("calc-average-region", "Mean: 12 (5 numbers)"),
        ],
    );
    let hundred: Vec<_> = (1..=100).map(|n| n.to_string()).collect();
    check(
        &hundred.join(" "),
        &[
            ("calc-count-region", "Count: 100"),
            ("calc-sum-region", "Sum: 5,050 (100 numbers, mean 50.5)"),
            ("calc-max-region", "Max: 100 (100 numbers)"),
        ],
    );
    check("2 3 4", &[("calc-product-region", "Product: 24 (3 numbers)")]);
    check("1\n2\n300", &[("calc-median-region", "Median: 2 (3 numbers)")]);
    check("1000000\n3000000", &[("calc-average-region", "Mean: 2,000,000 (2 numbers)")]);
    check("100\n250\n700\n", &[("calc-sum-region", "Sum: 1,050 (3 numbers, mean 350)")]);
}

#[test]
fn signs_and_fractions_are_kept() {
    check(
        "-5\n2.5\n10\n",
        &[
            ("calc-sum-region", "Sum: 7.5 (3 numbers, mean 2.5)"),
            ("calc-average-region", "Mean: 2.5 (3 numbers)"),
        ],
    );
    check("-5\n5\n0", &[("calc-sum-region", "Sum: 0 (3 numbers, mean 0)")]);
    check("-10\n-20\n", &[("calc-sum-region", "Sum: -30 (2 numbers, mean -15)")]);
    check("0.1\n0.2\n", &[("calc-sum-region", "Sum: 0.3 (2 numbers, mean 0.15)")]);
    check(
        "0.1 0.2 0.3",
        &[
            ("calc-sum-region", "Sum: 0.6 (3 numbers, mean 0.2)"),
            ("calc-product-region", "Product: 0.006 (3 numbers)"),
            ("calc-max-region", "Max: 0.3 (3 numbers)"),
        ],
    );
    check(
        "-2 -3 -4",
        &[
            ("calc-max-region", "Max: -2 (3 numbers)"),
            ("calc-min-region", "Min: -4 (3 numbers)"),
            ("calc-product-region", "Product: -24 (3 numbers)"),
        ],
    );
    check(
        "-5 -1 -3",
        &[("calc-max-region", "Max: -1 (3 numbers)"), ("calc-min-region", "Min: -5 (3 numbers)")],
    );
}

#[test]
fn numbers_are_read_out_of_prose() {
    check("コーヒー100😀\n紅茶200\n", &[("calc-sum-region", "Sum: 300 (2 numbers, mean 150)")]);
    check("１０ ２０ ３０", &[("calc-max-region", "Max: 30 (3 numbers)")]);
    check(
        "1,234 2,000",
        &[("calc-sum-region", "Sum: 3,234 (2 numbers, mean 1,617)"), ("calc-count-region", "Count: 2")],
    );
    check(
        "売上 1200 円、費用 800 円、差引 400 円",
        &[("calc-count-region", "Count: 3"), ("calc-max-region", "Max: 1,200 (3 numbers)")],
    );
    check("売上 1200 円 / 費用 800 円", &[("calc-count-region", "Count: 2")]);
    check(
        "コーヒー １，２００円😀 紅茶 0.1 と 0.2",
        &[("calc-sum-region", "Sum: 1,200.3 (3 numbers, mean 400.1)")],
    );
    check("-1.5 1", &[("calc-sum-region", "Sum: -0.5 (2 numbers, mean -0.25)")]);
}

#[test]
fn figures_that_are_not_settled_are_refused() {
    check(
        "42",
        &[
            ("calc-sum-region", "Sum: 42 (1 number, mean 42)"),
            ("calc-median-region", "Median: 42 (1 number)"),
            ("calc-average-region", "Mean: 42 (1 number)"),
            ("calc-max-region", "Max: 42 (1 number)"),
            ("calc-min-region", "Min: 42 (1 number)"),
            ("calc-count-region", "Count: 1"),
            ("calc-product-region", "Product: 42 (1 number)"),
            ("calc-variance-region", "Calc: at least two numbers are needed for a sample spread"),
            ("calc-stddev-region", "Calc: at least two numbers are needed for a sample spread"),
            ("calc-mode-region", "Calc: no number appears more than once"),
        ],
    );
    check(
        "1e300 1e300",
        &[
            ("calc-product-region", "Calc: the product is too large to be exact"),
            ("calc-mode-region", "Mode: 1e+300 (2 numbers)"),
        ],
    );
    check(
        "2 4",
        &[
            ("calc-variance-region", "Variance: 2 (2 numbers)"),
            ("calc-stddev-region", "Std deviation: 1.41421356237 (2 numbers)"),
        ],
    );
    check("4 5", &[("calc-mode-region", "Calc: no number appears more than once")]);
    check("4 4", &[("calc-mode-region", "Mode: 4 (2 numbers)")]);
    check("1e308 1e308", &[("calc-sum-region", "Calc: the numbers are too large")]);
}

#[test]
fn the_answer_is_killed_and_a_prefix_inserts_it() {
    let mut h = select_all("1000 234.5 ");
    h.keys("C-x * s");
    // 貼った先で計算に使えるよう、区切りは付けない
    assert_eq!((killed(&h), h.host.clipboard.as_deref()), ("1234.5", Some("1234.5")));
    assert_eq!(ans(&mut h), "1234.5");
    let mut h = select_all("10 20 ");
    h.keys("C-u C-x * s");
    assert_eq!(h.state(), "10 20 30|");
    assert_eq!(h.keys("C-/").text(), "10 20 ");
    for (command, text, answer) in [
        ("calc-sum-region", "1,000\n2,000", "3000"),
        ("calc-average-region", "1000000\n3000000", "2000000"),
        ("calc-max-region", "2 4 9", "9"),
    ] {
        assert_eq!(killed(&over(text, command)), answer);
    }
    for (command, text, after) in [
        ("calc-sum-region", "10\n20\n", "10\n20\n30"),
        ("calc-average-region", "10\n20\n", "10\n20\n15"),
        ("calc-max-region", "2 4 4 ", "2 4 4 4"),
        // 答えが無ければ、何も書かない
        ("calc-variance-region", "42 ", "42 "),
        ("calc-mode-region", "1 2 3", "1 2 3"),
        ("calc-product-region", "1e300 1e300", "1e300 1e300"),
    ] {
        let mut h = select_all(text);
        with_prefix(&mut h, Prefix::Universal(4), command);
        assert_eq!(h.text(), after, "{command}");
    }
}

#[test]
fn every_summary_becomes_the_last_answer() {
    let (variance, stddev) = (26.75 / 3., (26.75f64 / 3.).sqrt());
    for (command, answer) in [
        ("calc-count-region", 4.),
        ("calc-sum-region", 19.),
        ("calc-average-region", 4.75),
        ("calc-median-region", 4.),
        ("calc-min-region", 2.),
        ("calc-max-region", 9.),
        ("calc-variance-region", variance),
        ("calc-stddev-region", stddev),
        ("calc-mode-region", 4.),
        ("calc-product-region", 288.),
    ] {
        assert_eq!(ans(&mut over("2 4 4 9", command)), calc::number(answer), "{command}");
    }
}

#[test]
fn a_rectangle_is_one_column_of_a_table() {
    let mut h = rectangle("111 10 5\n222 20 5\nx\n444 30");
    assert_eq!(h.keys("C-x * s").message(), "Sum: 60 (3 numbers, mean 20)");
    let (table, small) = ("aaa 10\nbbb 20\nccc 30", "aaa 2\nbbb 3\nccc 4");
    for (command, text, message) in [
        ("calc-sum-region", table, "Sum: 60 (3 numbers, mean 20)"),
        ("calc-average-region", table, "Mean: 20 (3 numbers)"),
        ("calc-max-region", table, "Max: 30 (3 numbers)"),
        ("calc-count-region", small, "Count: 3"),
        ("calc-product-region", small, "Product: 24 (3 numbers)"),
        ("calc-sum-region", "aaa 10\nbb\nccc 30", "Sum: 40 (2 numbers, mean 20)"),
    ] {
        assert_eq!(rectangle(text).command(command).message(), message, "{command}");
    }
}

#[test]
fn the_statistics_open_beside_the_text() {
    let mut h = select_all("2 4 4 4 5 5 7 9");
    let here = h.window();
    for _ in 0..2 {
        h.keys("C-x h C-x * t");
        assert_eq!(h.message(), "Sum: 40 (8 numbers, mean 5)");
        assert_eq!((h.window(), h.frame().windows.len()), (here, 2));
    }
    let lists: Vec<_> = h.editor.buffers().filter(|(_, b)| b.name == "*Calc Statistics*").collect();
    let [(_, list)] = lists.as_slice() else { panic!("{} 個", lists.len()) };
    assert_eq!((list.kind, list.read_only), (BufferKind::Listing, true));
    assert!(list.text().to_string().contains("Median                      4.5\n"), "{}", list.text());
    assert_eq!(killed(&h), "");
    assert_eq!(ans(&mut h), "40");
    // 隣へ移れば、q で閉じる
    h.keys("C-x o q");
    assert_eq!((h.window(), h.frame().windows.len()), (here, 1));
}

#[test]
fn a_prefix_inserts_the_statistics_instead() {
    let h = over("100\n250\n700", "calc-stats-region");
    assert_eq!(h.message(), "Sum: 1,050 (3 numbers, mean 350)");
    let mut h = select_all("1 2 3\n");
    h.keys("C-u C-x * t");
    assert!(h.text().starts_with("1 2 3\nCount                       3\nSum  "), "{}", h.text());
    assert_eq!(h.frame().windows.len(), 1);
    assert_eq!(h.keys("C-/").text(), "1 2 3\n");
}
