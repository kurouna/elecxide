//! 元: elecxzy `keybinds/EmacsCommands.test.ts`、`utils/{electricPair,electricIndent,commentUtils,blankLineUtils}.test.ts`

use settings::Settings;
use testkit::{Harness, check};

#[test]
fn typing_replaces_the_selection() {
    check("a¦bc|d", "x", "ax|d");
    check("a¦bc|d", "Backspace", "a|d");
    check("a¦bc|d", "Enter", "a\n|d");
    check("a¦bc|d", "Tab", "a    |d");
}

#[test]
fn counts_repeat() {
    check("|", "C-u 4 x", "xxxx|");
    check("|", "C-u x", "xxxx|");
    check("|", "C-u C-u x", "xxxxxxxxxxxxxxxx|");
    check("|", "C-u 2 C-u 5", "55|");
    check("a|", "C-u 3 Enter", "a\n\n\n|");
}

#[test]
fn deleting_takes_whole_graphemes() {
    check("a👨‍👩‍👧|", "Backspace", "a|");
    check("|か\u{3099}き", "C-d", "|き");
    check("a|\nb", "C-d", "a|b");
    let mut h = Harness::new("|");
    assert_eq!(h.keys("Backspace").message(), "Beginning of buffer");
}

#[test]
fn newlines() {
    check("  ab|c", "C-j", "  ab\n  |c");
    check("　ab|", "C-j", "　ab\n　|");
    check("a|b", "C-o", "a|\nb");
    check(" | ab", "C-j", " \n |ab");
}

#[test]
fn blank_lines() {
    check("a\n\n|\n\nb", "C-x C-o", "a\n|\nb");
    check("a\n|\nb", "C-x C-o", "a\n|b");
    check("a|\n\n\nb", "C-x C-o", "a|\nb");
    check("a|\nb", "C-x C-o", "a|\nb");
    check("|\n\n\na", "C-x C-o", "|\na");
    check("a\n\n|\n", "C-x C-o", "a\n|\n");
}

#[test]
fn spaces() {
    check("a  | \tb", "M-\\", "a|b");
    check("a  |  b", "C-u M-\\", "a|  b");
    check("a　 |　b", "C-c Space", "a |b");
    check("a  | b", "C-u 0 C-c Space", "a|b");
}

#[test]
fn transposing() {
    check("ab|cd", "C-t", "acb|d");
    check("abc|", "C-t", "acb|");
    check("abc|\nd", "C-t", "acb|\nd");
    check("|ab", "C-t", "|ab");
    check("a😀|", "C-t", "😀a|");
    check("foo| bar", "M-t", "bar foo|");
    check("one. two.|", "M-t", "two. one|.");
    check("|foo bar", "M-t", "bar foo|");
    check("a\nb|\nc", "C-x C-t", "b\na\n|c");
    check("a\nb|", "C-x C-t", "b\na|");
    check("a|\nb", "C-x C-t", "a|\nb");
}

#[test]
fn joining() {
    check("a|b  \n  c", "M-^", "ab| c");
    check("日本|\n  語", "M-^", "日本|語");
    check("|\n  a", "M-^", "|a");
    check("a|\n\nb", "M-^", "a|\nb");
    check("a|\nb\nc", "C-u 2 M-^", "a b| c");
}

#[test]
fn duplicating() {
    // カーソルは元の所に残る
    check("a|b\nc", "C-c l", "a|b\nab\nc");
    check("¦ab|c", "C-c l", "ab|abc");
    check("|ab¦c", "C-c l", "|ababc");
    check("a|b", "C-u 2 C-c l", "a|b\nab\nab");
}

#[test]
fn letter_case() {
    check("|foo bar", "M-u", "FOO| bar");
    check("|FOO", "M-l", "foo|");
    check("|  fOO", "M-c", "  Foo|");
    check("|straße", "M-u", "STRASSE|");
}

fn rust(before: &str, keys: &str) -> String {
    let mut h = Harness::default();
    h.open("a.rs", before);
    h.keys(keys);
    h.state()
}

/// 同じ文字に置き換えただけなら、変えたことにしない。
#[test]
fn nothing_changed_is_not_a_change() {
    for (before, keys, command) in
        [("a |b", "", "just-one-space"), ("|ABC", "", "upcase-word"), ("|a\nb\n", "C-x h", "sort-lines")]
    {
        let mut h = Harness::new(before);
        if !keys.is_empty() {
            h.keys(keys);
        }
        h.command(command);
        assert!(!h.editor.buffer().is_modified(), "{command}");
    }
    // 変わる所と変わらない所が混ざっていても、変わる所は変わる
    check("|aB", "M-u", "AB|");
}

#[test]
fn comments() {
    assert_eq!(rust("  a|b", "M-;"), "  // a|b");
    assert_eq!(rust("  // a|b", "M-;"), "  a|b");
    assert_eq!(rust("¦a\n\nb|", "M-;"), "// a\n\n// b|");
    assert_eq!(rust("¦// a\n// b|", "M-;"), "a\nb|");
    // 1 行でもコメントでなければ、全部をコメントにする
    assert_eq!(rust("¦// a\nb|", "M-;"), "// // a\n// b|");
    assert_eq!(rust("a|\nb\nc", "C-x C-; C-x C-;"), "// a\n// b\n|c");
    // 選んでいれば、その行だけを変えて動かない
    assert_eq!(rust("¦a\nb|\nc", "C-x C-;"), "// a\n// b|\nc");
    // `C-x C-;` は行に働く。終わりが `}` の行頭でも、その行を外すと括弧が合わなくなる。`M-;` は選んだ所だけ
    for end in ["|}\n", "}|\n", "}\n|"] {
        let once = rust(&format!("¦fn a() {{\n    b();\n{end}"), "C-x C-;");
        assert_eq!(once.replace('|', ""), "// fn a() {\n    // b();\n// }\n", "{end:?}");
        let back = rust(&format!("¦// fn a() {{\n    // b();\n{}", end.replace('}', "// }")), "C-x C-;");
        assert_eq!(back.replace('|', ""), "fn a() {\n    b();\n}\n", "{end:?}");
    }
    assert_eq!(rust("¦a\n|b", "M-;"), "// a\n|b");
    let mut h = Harness::default();
    h.open("a.html", "a|b");
    assert_eq!(h.keys("M-;").text(), "<!-- ab -->");
    let mut h = Harness::new("a|");
    assert_eq!(h.keys("M-;").message(), "No comment syntax is defined for Text");
}

fn in_file(name: &str, before: &str, keys: &str) -> String {
    let mut h = Harness::default();
    h.open(name, before);
    h.keys(keys).state()
}

/// 名前の初めが印と同じでも、印ではない。
#[test]
fn a_word_that_starts_like_a_mark_is_not_a_comment() {
    let batch = |before: &str, keys: &str| in_file("a.bat", before, keys);
    assert_eq!(batch("REMOTE=a|", "M-;"), "REM REMOTE=a|");
    assert_eq!(batch("REMOTE=a|", "C-x C-;"), "REM REMOTE=a|".replace('|', "").replacen("REM", "|REM", 1));
    assert_eq!(batch("¦REM a\nREMOTE=a|", "M-;"), "REM REM a\nREM REMOTE=a|");
    assert_eq!(batch("¦REM ==\nREM\nREM Build|", "M-;"), "==\n\nBuild|");
    let mut h = Harness::default();
    h.open("a.bat", "REMOTE=a|");
    h.keys("C-Space C-a").command("uncomment-region");
    assert_eq!(h.text(), "REMOTE=a");
    // 記号で終わる印は、すぐ後に字が続いてもよい
    assert_eq!(rust("//a|", "M-;"), "a|");
    assert_eq!(in_file("a.py", "#a|", "M-;"), "a|");
}

/// 続けて押すとブロックを進める。空の行は通り過ぎる。
#[test]
fn commenting_line_by_line_passes_empty_lines() {
    assert_eq!(rust("a\n|\nb", "C-x C-;"), "a\n\n|b");
    assert_eq!(rust("a\n|", "C-x C-; C-x C-;"), "a\n|");
    assert_eq!(rust("  |\nb", "C-x C-;"), "  \n|b");
    assert_eq!(
        rust("a\nb\nc|", "C-u - C-x C-; C-u - C-x C-;"),
        "a\n|// b\n// c".replace("|// b", "// b").replacen("a", "|a", 1)
    );
    assert_eq!(rust("a\nb\nc\nd|", "C-u - 2 C-x C-;"), "a\n|b\n// c\n// d");
}

/// 行の前後と印の中での、カーソルの行き先。
#[test]
fn the_cursor_follows_the_text_when_commenting() {
    assert_eq!(rust("|  ab", "M-;"), "|  // ab");
    assert_eq!(rust("  // |ab", "M-;"), "  |ab");
    assert_eq!(rust("  /|/ ab", "M-;"), "  |ab");
    assert_eq!(rust("  // ab|", "M-;"), "  ab|");
    assert_eq!(in_file("a.html", "¦<!-- a -->\n<!-- b -->|", "M-;"), "a\nb|");
    assert_eq!(in_file("a.html", "<!-- a|", "M-;"), "<!-- <!-- a| -->", "閉じていなければ、コメントではない");
}

fn with(settings: Settings, before: &str) -> Harness {
    let mut h = Harness::with_settings(settings);
    h.open("t.txt", before);
    h
}

#[test]
fn electric_pairs() {
    let pairs = |before: &str, typed: &str| {
        let mut h = with(Settings { electric_pair: true, ..Settings::default() }, before);
        h.type_text(typed);
        h.state()
    };
    assert_eq!(pairs("|", "("), "(|)");
    assert_eq!(pairs("は|", "「"), "は「|」");
    assert_eq!(pairs("|a", "("), "(|a", "すぐ後ろに語があれば対にしない");
    assert_eq!(pairs("\\|", "("), "\\(|");
    assert_eq!(pairs("don|", "'"), "don'|");
    assert_eq!(pairs("|", "()"), "()|", "閉じ括弧はすり抜ける");
    assert_eq!(pairs("\\|)", ")"), "\\)|)");
    assert_eq!(pairs("¦ab|", "("), "(¦ab|)");
    assert_eq!(pairs("|ab¦", "'"), "'|ab¦'");
}

#[test]
fn electric_indent_opens_a_block() {
    let options = Settings { electric_pair: true, electric_indent: true, ..Settings::default() };
    assert_eq!(with(options.clone(), "  f {|}").keys("Enter").state(), "  f {\n      |\n  }");
    assert_eq!(with(options, "  ab|").keys("Enter").state(), "  ab\n  |");
}

#[test]
fn overwriting() {
    let mut h = Harness::new("|abc\nd");
    h.keys("Insert").type_text("xyzw");
    assert_eq!(h.state(), "xyzw|\nd", "行末を越えたら挿入になる");
}

#[test]
fn quoting_inserts_the_key_itself() {
    check("|", "C-q Tab", "\t|");
    check("|", "C-q C-a", "\u{1}|");
    check("|", "C-u 3 C-q Tab", "\t\t\t|");
    check("|", "C-q a b", "ab|");
    check("h¦ell|o", "C-q Tab", "h\t|o");
}

#[test]
fn dynamic_completion_cycles() {
    let mut h = Harness::new("format fold\nfo| former");
    h.keys("M-/");
    assert_eq!(h.state(), "format fold\nfold| former");
    h.keys("M-/");
    assert_eq!(h.state(), "format fold\nformat| former");
    h.keys("M-/");
    assert_eq!(h.state(), "format fold\nformer| former");
    h.keys("M-/");
    assert_eq!(h.message(), "No further dynamic expansion found");
}

#[test]
fn sorting_and_trimming() {
    let mut h = Harness::new("¦b\nc\na\n|z");
    h.command("sort-lines");
    assert_eq!(h.text(), "a\nb\nc\nz");
    let mut h = Harness::new("a  \nb　|\nc");
    h.command("delete-trailing-whitespace");
    assert_eq!(h.state(), "a\nb|\nc");
}

#[test]
fn a_read_only_buffer_refuses_edits() {
    let mut h = Harness::new("ab|c");
    h.keys("C-x C-q");
    for keys in ["x", "Backspace", "C-k", "C-y", "Enter", "C-t", "C-/", "C-q x"] {
        assert_eq!(h.keys(keys).message(), "Buffer is read-only", "{keys}");
    }
    assert_eq!(h.text(), "abc");
}

/// 回数と長さの積は、確保する前に確かめる。
#[test]
fn a_huge_repetition_is_refused() {
    let line = "x".repeat(1024 * 1024);
    for keys in ["C-u 9 9 9 9 C-c l", "C-x h C-u 9 9 9 9 C-c l", "C-u 1 0 0 0 C-y"] {
        let mut h = Harness::new(&format!("|{line}"));
        h.keys("C-x h M-w C-g M-<");
        assert_eq!(h.keys(keys).message(), "Too long: over 67108864 bytes at once", "{keys}");
        assert_eq!(h.text(), line, "{keys}");
    }
}

/// 元: elecxzy `keybinds/EmacsCommands.transpose.test.ts`
#[test]
fn sentences_and_paragraphs_are_swapped_as_one_step() {
    let mut h = Harness::new("One. Two. Thr|ee.");
    h.command("transpose-sentences");
    assert_eq!(h.state(), "One. Three. Two.|");
    h.keys("C-/");
    assert_eq!(h.text(), "One. Two. Three.");
    let mut h = Harness::new("a\n\nb|\nc\n");
    h.command("transpose-paragraphs");
    assert_eq!(h.state(), "b\nc\n\na|\n");
}

/// 元: elecxzy `keybinds/EmacsCommands.insertDatetime.test.ts`
#[test]
fn the_date_goes_in_as_one_step() {
    let mut h = Harness::new("|");
    h.type_text("x").command("insert-datetime");
    assert_eq!(h.state(), "x2026/03/04 05:06|");
    h.keys("C-/");
    assert_eq!(h.text(), "x");
    h.keys("C-u M-x").type_text("insert-datetime").keys("Enter");
    assert_eq!(h.editor.prompt().expect("prompt").0, "DateTime format (default YYYY/MM/DD HH:mm): ");
    h.type_text("YYYY[年]M[月]").keys("Enter");
    assert_eq!(h.text(), "x2026年3月");
    h.keys("C-u M-x").type_text("insert-datetime").keys("Enter Enter");
    assert_eq!(h.text(), "x2026年3月2026/03/04 05:06");
}

/// 自動で入った閉じ括弧は、開き括弧と一緒に消える。
#[test]
fn an_empty_pair_is_deleted_together() {
    for (start, keys, end) in [
        ("|", "( Backspace", "|"),
        ("a[|]b", "Backspace", "a|b"),
        ("(|]", "Backspace", "|]"),
        ("((|))", "C-u 2 Backspace", "|))"),
        ("(|)", "C-d", "(|"),
    ] {
        let mut h = Harness::new(start);
        h.editor.configure(Settings { electric_pair: true, ..Settings::default() });
        assert_eq!(h.keys(keys).state(), end, "{start}");
    }
    check("(|)", "Backspace", "|)");
}

/// 上書き中に消しても、後ろの字の桁は動かない。
#[test]
fn deleting_back_while_overwriting_leaves_spaces() {
    for (start, keys, end) in [
        ("ab|c", "Backspace", "a| c"),
        ("abc|d", "C-u 2 Backspace", "a|  d"),
        ("a日|c", "Backspace", "a|  c"),
        ("a\n|b", "Backspace", "a|b"),
        ("a\nb|c", "C-u 2 Backspace", "a|c"),
        ("a\nbcd|e", "C-u 4 Backspace", "a|  e"),
        ("a\u{200b}|b", "Backspace", "a| b"),
        ("a\t|b", "Backspace", "a|   b"),
        ("\t|b", "Backspace", "|    b"),
        ("(|)", "Backspace", "| )"),
        ("ab|", "Backspace", "a|"),
        ("ab|\nc", "Backspace", "a|\nc"),
        ("a|bc", "C-d", "a|c"),
    ] {
        let mut h = Harness::new(start);
        h.command("toggle-overwrite-mode");
        assert_eq!(h.keys(keys).state(), end, "{start} {keys}");
    }
}

/// 打ち終えた語を、戻らずに直せる。
#[test]
fn a_negative_count_changes_the_words_before() {
    check("one two|", "C-u - M-u", "one TWO|");
    check("one two| x", "C-u - 2 M-c", "One Two| x");
    check("ONE tw|O", "C-u - M-l", "ONE tw|O");
    check("a B|", "C-u - 9 M-l", "a b|");
}

#[test]
fn a_swap_needs_a_direction_it_knows() {
    for keys in ["C-u 0 C-t", "C-u - M-t"] {
        let mut h = Harness::new("ab|cd");
        h.keys(keys);
        assert_eq!(
            (h.text().as_str(), h.message()),
            ("abcd", "Cannot swap with a zero or negative argument")
        );
    }
}

/// 桁の多すぎる回数でも、先が無くなれば止まる。
#[test]
fn a_count_beyond_all_numbers_stops_at_the_end() {
    let nines = "9 ".repeat(25);
    check("a| b", &format!("C-u {nines}M-u"), "a B|");
    check("a b|c", &format!("C-u - {nines}C-d"), "|c");
    check("a b|c", &format!("C-u - {nines}Backspace"), "a b|");
}

/// 0 回は、何もしない。できなかったのではない。
#[test]
fn zero_times_does_nothing() {
    for keys in ["C-d", "Backspace", "M-d", "M-Backspace", "C-f", "C-n", "C-o", "C-j", "x", "M-z x"] {
        for before in ["|", "|ab", "ab|", "a|b\nc"] {
            let mut h = Harness::new(before);
            h.keys(&format!("C-u 0 {keys}"));
            assert_eq!((h.state().as_str(), h.message()), (before, ""), "{keys}");
        }
    }
    let mut h = Harness::new("a\n|b");
    assert_eq!(
        (h.keys("C-u 0 C-k").state().as_str(), h.message()),
        ("a\n|b", ""),
        "行頭までは、もう何も無い"
    );
    for keys in ["C-d", "Backspace", "C-x C-;"] {
        let mut h = Harness::new("a\n¦b|c");
        assert_eq!(h.keys(&format!("C-u 0 {keys}")).text(), "a\nbc", "選んでいても: {keys}");
    }
    let mut h = Harness::new("|");
    assert_eq!(h.type_text("ab").keys("C-u 0 C-/").text(), "ab");
}

/// まとめて消すのは、ただの `Backspace` だけ。
#[test]
fn only_a_plain_backspace_takes_both_brackets() {
    for (keys, after) in
        [("Backspace", "x|"), ("C-u - C-d", "x|)"), ("C-u 1 Backspace", "x|)"), ("C-u 2 Backspace", "|)")]
    {
        let mut h = Harness::with_settings(Settings { electric_pair: true, ..Settings::default() });
        h.open("a.txt", "x(|)");
        assert_eq!(h.keys(keys).state(), after, "{keys}");
    }
}

/// 逆順にするのは、前置引数があるとき。数が何かは見ない。
#[test]
fn sorting_is_reversed_by_any_argument() {
    for (prefix, after) in [
        ("", "a\nb\nc"),
        ("C-u", "c\nb\na"),
        ("C-u 0", "c\nb\na"),
        ("C-u 1", "c\nb\na"),
        ("C-u 5", "c\nb\na"),
    ] {
        let mut h = Harness::new("¦b\na\nc|");
        if !prefix.is_empty() {
            h.keys(prefix);
        }
        h.keys("M-x").type_text("sort-lines").keys("Enter");
        assert_eq!(h.text(), after, "{prefix}");
    }
}
