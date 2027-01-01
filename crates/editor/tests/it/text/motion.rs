//! 元: elecxzy `keybinds/EmacsCommands.test.ts` (移動)、`core/Buffer.test.ts` (goal column)

use settings::Settings;
use testkit::{Harness, check};

#[test]
fn characters() {
    check("a|b", "C-f", "ab|");
    check("a|b", "C-b", "|ab");
    check("|a👨‍👩‍👧b", "C-f C-f", "a👨‍👩‍👧|b");
    check("|abcdef", "C-u 3 C-f", "abc|def");
    check("abcdef|", "C-u - 2 C-f", "abcd|ef");
    check("|abcdef", "C-u C-f", "abcd|ef");
}

#[test]
fn the_edges_are_reported() {
    let mut h = Harness::new("a|");
    assert_eq!(h.keys("C-f").message(), "End of buffer");
    assert_eq!(h.keys("C-b C-b").message(), "Beginning of buffer");
    assert_eq!(h.keys("C-p").message(), "Beginning of buffer");
}

#[test]
fn lines_keep_the_column() {
    check("abcd|e\nab\nabcdef", "C-n C-n", "abcde\nab\nabcd|ef");
    // 全角は 2 桁
    check("あい|う\nabcdef", "C-n", "あいう\nabcd|ef");
    // 途中で横に動いたら、そこからの桁になる
    check("abcd|e\nab\nabcdef", "C-n C-e C-n", "abcde\nab\nab|cdef");
    check("|a\nb\nc", "C-u 2 C-n", "a\nb\n|c");
}

#[test]
fn line_edges() {
    check("ab\nc|d", "C-a", "ab\n|cd");
    check("ab\nc|d\n", "C-e", "ab\ncd|\n");
    check("  a|b", "M-m", "  |ab");
    check("　　a|b", "M-m", "　　|ab");
}

#[test]
fn words_and_sentences() {
    check("|foo bar", "M-f", "foo| bar");
    check("foo bar|", "M-b", "foo |bar");
    check("|これはペンです。", "M-f", "これ|はペンです。");
    check("|一つ目。二つ目。", "M-e", "一つ目。|二つ目。");
}

#[test]
fn buffer_edges_leave_a_mark() {
    check("ab|c", "M-<", "|abc");
    check("ab|c", "M-> C-u C-Space", "ab|c");
    check("|1\n2\n3\n4\n5\n6\n7\n8\n9\n10", "C-u 5 M-<", "1\n2\n3\n4\n5\n6\n|7\n8\n9\n10");
}

#[test]
fn going_to_a_line_or_a_character() {
    check("|a\nb\nc", "M-g g 3 Enter", "a\nb\n|c");
    check("|a\nb", "M-g g 9 9 Enter", "a\n|b");
    check("|あいう", "M-g c 3 Enter", "あい|う");
    let mut h = Harness::new("|a");
    h.keys("M-g g x Enter");
    assert!(h.editor.prompt().is_some(), "数でなければ、閉じずに打ち直せる");
}

fn lines(n: usize) -> String {
    (0..n).map(|i| format!("{i}\n")).collect()
}

fn first_line(h: &Harness) -> usize {
    h.frame().windows[0].rows[0].line
}

#[test]
fn pages_overlap_and_keep_the_cursor_height() {
    let mut h = Harness::new(&format!("|{}", lines(200)));
    h.keys("C-n C-n C-v");
    assert_eq!((first_line(&h), h.editor.buffer().text().line_of(h.editor.view().cursor())), (22, 24));
    h.keys("M-v");
    assert_eq!((first_line(&h), h.editor.buffer().text().line_of(h.editor.view().cursor())), (0, 2));
}

#[test]
fn recentering() {
    let mut h = Harness::new(&format!("|{}", lines(200)));
    h.keys("M-g g 1 0 0 Enter C-l");
    assert_eq!(first_line(&h), 99 - 11);
    h.keys("C-u 0 C-l");
    assert_eq!(first_line(&h), 99);
    h.keys("C-u - C-l");
    assert_eq!(first_line(&h), 99 - 23);
    h.keys("C-u C-l");
    assert_eq!(first_line(&h), 99 - 11, "数を打たなければ、真ん中");
}

#[test]
fn a_number_before_the_command_is_not_asked_again() {
    check("|a\nb\nc", "C-u 3 M-g g", "a\nb\n|c");
    check("|abcde", "C-u 3 M-g c", "ab|cde");
    // 数を打っていなければ尋ねる
    check("|a\nb\nc", "C-u M-g g 2 Enter", "a\n|b\nc");
}

#[test]
fn absurd_numbers_go_to_the_ends() {
    for (number, end) in [(i64::MIN, "|a\nb"), (0, "|a\nb"), (i64::MAX, "a\n|b")] {
        let mut h = Harness::new("a|\nb");
        h.keys("M-g g").type_text(&number.to_string()).keys("Enter");
        assert_eq!(h.state(), end, "{number}");
    }
    let mut h = Harness::new("ab|");
    h.keys("M-x").type_text("goto-char").keys("Enter").type_text(&i64::MIN.to_string()).keys("Enter");
    assert_eq!(h.state(), "|ab");
}

#[test]
fn going_to_a_column() {
    let go = |column: &str| {
        let mut h = Harness::new("xx\n|日本a");
        h.command("move-to-column").type_text(column).keys("Enter");
        h.state()
    };
    assert_eq!((go("1"), go("3")), ("xx\n|日本a".into(), "xx\n日|本a".into()));
    assert_eq!((go("99"), go("0")), ("xx\n日本a|".into(), "xx\n|日本a".into()));
}

#[test]
fn sentences_are_walked_both_ways() {
    let mut h = Harness::new("One. Two is here. 三つ目。四つ目|");
    for state in [
        "One. Two is here. 三つ目。|四つ目",
        "One. Two is here. |三つ目。四つ目",
        "One. |Two is here. 三つ目。四つ目",
        "|One. Two is here. 三つ目。四つ目",
    ] {
        h.keys("M-a");
        assert_eq!(h.state(), state);
    }
}

/// 隣のペインだけが動き、カーソルと選んでいるペインは変わらない。
#[test]
fn the_other_pane_scrolls_without_being_chosen() {
    let mut h = Harness::new(&(0..400).fold("|".to_owned(), |text, i| format!("{text}{i}\n")));
    h.keys("C-x 2");
    let here = h.window();
    let tops = |h: &Harness| -> Vec<(bool, String)> {
        h.frame().windows.iter().map(|w| (w.id == here, w.rows[0].text.clone())).collect()
    };
    let before = tops(&h);
    h.keys("C-M-v");
    let after = tops(&h);
    for ((is_here, old), (_, new)) in before.iter().zip(&after) {
        assert_eq!(*is_here, old == new, "{before:?} {after:?}");
    }
    assert_eq!((h.window(), h.editor.view().cursor()), (here, 0));
    h.keys("C-M-V");
    assert_eq!(tops(&h), before);
}

/// 選んでいる途中で飛ぶと、選択が伸びる。始まりは動かない。
#[test]
fn a_jump_extends_the_selection() {
    for keys in ["M-g g 3 Enter", "M-g c 7 Enter", "M->", "M-s l t h r e e Enter", "C-x r j a"] {
        let mut h = Harness::new("one\ntwo\n|three");
        h.keys("C-x r Space a M-< C-f C-Space").keys(keys);
        assert!(h.state().starts_with("o¦ne\nt"), "{keys}: {}", h.state());
    }
}

/// 飛んだ先の前後が見える。
#[test]
fn going_to_a_line_puts_it_in_the_middle() {
    let mut h = Harness::new(&format!("|{}", "x\n".repeat(200)));
    h.keys("M-g g 1 0 0 Enter");
    let window = h.frame().windows.remove(0);
    let row = window.rows.iter().position(|row| row.line == 99).expect("shown");
    let rows = window.rows.len();
    assert!((rows / 2 - 2..rows / 2 + 2).contains(&row), "{row} / {rows}");
}

/// 折り返していてもいなくても、短い行をはさんで元の桁へ戻る。`C-n` と交互に打っても、折り返していなければ同じこと。
#[test]
fn whole_lines_keep_the_column_across_short_ones() {
    for is_wrapping in [false, true] {
        let mut h = Harness::with_settings(Settings { line_wrapping: is_wrapping, ..Settings::default() });
        h.open("a.txt", "abcdefgh|ij\nxy\n\t漢字xyz\nklmnopqrst");
        let mut at = Vec::new();
        for command in ["next", "next", "next", "previous", "previous", "previous"] {
            h.command(&format!("{command}-logical-line"));
            let text = h.editor.buffer().text();
            at.push(text.line_col(h.editor.view().cursor()));
        }
        let at: Vec<_> = at.into_iter().map(|at| (at.line, at.col)).collect();
        assert_eq!(at, [(1, 2), (2, 7), (3, 8), (2, 7), (1, 2), (0, 8)], "{is_wrapping}");
        // 横に動けば、そこから数え直す
        h.command("next-logical-line").keys("C-b").command("next-logical-line");
        assert_eq!(h.editor.buffer().text().line_col(h.editor.view().cursor()).col, 0);
    }
    let mut h = Harness::new("abcdefgh|ij\nxy\nklmnopqrst");
    h.keys("C-n").command("next-logical-line");
    assert_eq!(h.state(), "abcdefghij\nxy\nklmnopqr|st");
}
