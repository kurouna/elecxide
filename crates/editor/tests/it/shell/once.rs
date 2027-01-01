//! `shell-command`。元: elecxzy `src/keybinds/ShellCommandCommands.test.ts`

use constants::shell::COMMAND_MAX_CHARS;
use settings::Settings;
use shell::{End, Ran};
use testkit::{Harness, root};

use super::{asked, buffer, count, fine, finish, is_canceled, ran};

const OUTPUT: &str = "*Shell Command Output*";

#[test]
fn a_command_runs_where_the_file_is() {
    let mut h = Harness::with_settings(Settings { shell_timeout: 7, ..Settings::default() });
    h.open("sub/a.txt", "one¦ two| three");
    h.keys("M-!").type_text(" echo hi ").keys("Enter");
    let run = asked(&h).1;
    assert_eq!((run.line.as_str(), run.dir, run.input), ("echo hi", root().join("sub"), None));
    assert_eq!((run.seconds, run.is_from_path), (7, false));
    assert_eq!(h.message(), "Running: echo hi… (C-g to cancel)");
    fine(&mut h, "hi\r\n");
    assert_eq!((h.message(), buffer(&h, OUTPUT)), ("hi", None));
    assert_eq!(h.state(), "one¦ two| three");
}

#[test]
fn only_one_ordinary_line_is_run() {
    let mut h = Harness::new("a¦b|");
    h.keys("M-! Enter");
    h.type_text("   ").keys("Enter C-g");
    for bad in ["", " ", "a\nb", "a\tb\u{1b}", &"x".repeat(COMMAND_MAX_CHARS + 1)] {
        h.execute("shell-command", &[bad]);
        assert_ne!(h.message(), "", "{bad:?}");
    }
    assert_eq!(count(&h), 0);
    h.execute("shell-command", &[&"x".repeat(COMMAND_MAX_CHARS)]);
    assert_eq!(count(&h), 1);
}

#[test]
fn longer_output_is_shown_beside_and_reused() {
    let mut h = Harness::new("a|b");
    let here = h.window();
    h.execute("shell-command", &["dir"]);
    fine(&mut h, "one\ntwo\n");
    assert_eq!(buffer(&h, OUTPUT).as_deref(), Some("one\ntwo\n"));
    assert_eq!((h.window(), h.state()), (here, "a|b".into()));
    assert_eq!(h.editor.windows().ids().len(), 2);
    assert_eq!(h.message(), format!("Shell command: shown in {OUTPUT}"));
    h.execute("shell-command", &["dir"]);
    finish(&mut h, ran("three\nfour\n", End::Exited(Some(2))));
    assert_eq!(buffer(&h, OUTPUT).as_deref(), Some("three\nfour\n"));
    assert_eq!(h.editor.windows().ids().len(), 2);
    assert_eq!(h.message(), "Shell command exited with code 2");
    h.keys("C-x o").type_text("x");
    assert_eq!(h.text(), "three\nfour\n", "書き換えられない");
}

#[test]
fn a_host_that_cannot_run_it_is_told() {
    let mut h = Harness::new("|");
    h.execute("shell-command", &["dir"]);
    let request = asked(&h).0;
    h.answer_to(request, editor::Reply::Ran(Err("no shell".into())), true);
    assert_eq!(h.message(), "no shell");
}

#[test]
fn a_prefix_puts_the_output_in_the_text() {
    let mut h = Harness::new("ab|cd");
    h.keys("C-u M-!").type_text("x").keys("Enter");
    fine(&mut h, "1\n2\n");
    assert_eq!((h.state().as_str(), h.message()), ("ab1\n2\n|cd", "Shell command: inserted"));
    h.keys("C-/");
    assert_eq!(h.text(), "abcd");
}

#[test]
fn the_region_is_sent_and_replaced() {
    for text in ["say ¦hello| world", "say |hello¦ world"] {
        let mut h = Harness::new(text);
        h.keys("M-|").type_text("up").keys("Enter");
        assert_eq!(asked(&h).1.input.as_deref(), Some("hello"));
        fine(&mut h, "HELLO");
        assert_eq!((h.message(), h.text().as_str()), ("HELLO", "say hello world"));

        h.keys("C-u M-|").type_text("up").keys("Enter");
        fine(&mut h, "HELLO!");
        assert_eq!(h.state().replace('¦', ""), "say HELLO!| world");
        h.keys("C-/");
        assert_eq!(h.text(), "say hello world");
    }
}

#[test]
fn a_region_is_needed_before_asking() {
    for text in ["ab|", "a|¦b"] {
        let mut h = Harness::new(text);
        h.keys("M-|").type_text("x");
        assert_eq!(count(&h), 0);
        assert!(h.text().contains('x'), "尋ねていない: {}", h.text());
    }
}

/// 途中までの答えや、失敗の知らせで、本文を失わせない。
#[test]
fn only_a_whole_answer_replaces_the_region() {
    let cut = Ran { is_cut: true, ..ran("X\nY", End::Exited(Some(0))) };
    let bad = [End::Exited(Some(1)), End::Exited(None), End::TimedOut].map(|end| ran("X\nY", end));
    for bad in bad.into_iter().chain([cut]) {
        let mut h = Harness::new("¦hello| world");
        h.keys("C-u M-|").type_text("x").keys("Enter");
        finish(&mut h, bad.clone());
        assert_eq!(h.text(), "hello world", "{bad:?}");
        assert!(buffer(&h, OUTPUT).is_some_and(|t| t.starts_with("X\nY\n")), "{bad:?}");
    }
    // 改行をそろえた分だけ短くなっても、カーソルは入れた文字の終わり
    let mut h = Harness::new("a|b");
    h.keys("C-u M-!").type_text("x").keys("Enter");
    fine(&mut h, "1\r\n2\r\n3\r\n");
    assert_eq!(h.state(), "a1\n2\n3\n|b");
    // 無くなるのが答えなら、消す
    let mut h = Harness::new("¦hello| world");
    h.keys("C-u M-|").type_text("x").keys("Enter");
    let warned = Ran { errors: "\nwarning\n".into(), ..ran("", End::Exited(Some(0))) };
    finish(&mut h, warned);
    assert_eq!((h.text().as_str(), h.message()), (" world", "Shell command: inserted (warning)"));
}

#[test]
fn the_place_follows_edits_made_meanwhile() {
    let mut h = Harness::new("one\n¦two|\nthree");
    h.keys("C-u M-|").type_text("x").keys("Enter");
    h.keys("M-< C-Space").type_text("zero ");
    fine(&mut h, "TWO");
    assert_eq!(h.state().replace('¦', ""), "zero |one\nTWO\nthree", "書いている所に居てもらう");

    let mut h = Harness::new("one\n¦two|\nthree");
    h.keys("C-u M-|").type_text("x").keys("Enter M-> C-Space").type_text("!");
    fine(&mut h, "2");
    assert_eq!(h.state().replace('¦', ""), "one\n2\nthree!|");
}

#[test]
fn an_answer_with_no_place_to_go_is_still_shown() {
    let start = || {
        let mut h = Harness::new("¦two| x");
        h.open("other.txt", "|");
        h.execute("switch-to-buffer", &["test.txt"]);
        h.keys("C-u M-|").type_text("x").keys("Enter");
        h
    };
    let mut h = start();
    h.keys("C-Space Backspace").type_text("O");
    fine(&mut h, "TWO");
    assert_eq!((h.text().as_str(), buffer(&h, OUTPUT).as_deref()), ("twO x", Some("TWO")));
    assert_eq!(h.message(), format!("The text has changed meanwhile: shown in {OUTPUT}"));

    let mut h = start();
    h.execute("kill-buffer", &["test.txt"]);
    fine(&mut h, "TWO");
    assert_eq!(buffer(&h, OUTPUT).as_deref(), Some("TWO"));
    assert_eq!(h.message(), format!("The buffer is gone: shown in {OUTPUT}"));

    let mut h = start();
    h.command("read-only-mode");
    fine(&mut h, "TWO");
    assert_eq!((h.text().as_str(), buffer(&h, OUTPUT).as_deref()), ("two x", Some("TWO")));
}

/// 別のバッファを見ていても、頼んだ所に入る。
#[test]
fn the_answer_goes_to_the_buffer_that_asked() {
    let mut h = Harness::new("ab|cd");
    h.keys("C-u M-!").type_text("x").keys("Enter");
    h.open("other.txt", "oth|er");
    fine(&mut h, "!");
    assert_eq!((h.state().as_str(), buffer(&h, "test.txt").as_deref()), ("oth|er", Some("ab!cd")));
}

#[test]
fn a_read_only_buffer_is_refused_only_with_a_prefix() {
    let mut h = Harness::new("a¦b|");
    h.command("read-only-mode");
    for keys in ["C-u M-!", "C-u M-|"] {
        h.keys(keys);
        assert_eq!(h.message(), "Buffer is read-only", "尋ねる前に");
    }
    h.keys("M-!").type_text("x").keys("Enter");
    assert_eq!(count(&h), 1);
}

#[test]
fn quitting_ends_what_is_waited_for() {
    let mut h = Harness::new("a|b");
    h.keys("C-u M-!").type_text("x").keys("Enter");
    let request = asked(&h).0;
    h.keys("C-g");
    assert!(is_canceled(&h, request));
    assert_eq!(h.message(), "Canceled");
    // もう送られていた答えは、捨てる
    fine(&mut h, "late");
    assert_eq!((h.text().as_str(), h.message()), ("ab", "Canceled"));
    h.keys("C-g");
    assert_eq!(h.message(), "Quit");
    h.elapse();
    assert_eq!(h.message(), "Quit", "秒数を出し続けない");
}

#[test]
fn the_seconds_are_told_without_hiding_other_messages() {
    let mut h = Harness::new("a|b");
    h.execute("shell-command", &["x"]);
    h.elapse();
    h.elapse();
    assert_eq!(h.message(), "Running: x… 2s (C-g to cancel)");
    h.execute("undo", &[]);
    let told = h.message().to_owned();
    h.elapse();
    assert_eq!(h.message(), told);
    h.keys("C-f");
    assert_eq!(h.message(), "");
    h.elapse();
    assert_eq!(h.message(), "Running: x… 4s (C-g to cancel)");
    fine(&mut h, "done");
    h.elapse();
    assert_eq!(h.message(), "done");
}

#[test]
fn one_runs_at_a_time_unless_the_user_says_so() {
    let mut h = Harness::new("a|b");
    h.keys("M-!").type_text("one").keys("Enter");
    let first = asked(&h).0;
    h.keys("M-!").type_text("two").keys("Enter");
    h.type_text("n");
    assert_eq!((count(&h), is_canceled(&h, first)), (1, false));
    h.keys("M-!").type_text("two").keys("Enter").type_text("y");
    assert_eq!((count(&h), is_canceled(&h, first)), (2, true));
    assert_eq!(asked(&h).1.line, "two");
    h.answer_to(first, editor::Reply::Ran(Ok(ran("late", End::Stopped))), true);
    assert_eq!(h.message(), "Running: two… (C-g to cancel)");
    fine(&mut h, "2");
    h.keys("M-!").type_text("three").keys("Enter");
    assert_eq!(count(&h), 3, "終わった後は確かめない");
}

/// 見えている選択だけを送り、間の文字は入れ替えない。
#[test]
fn a_rectangle_is_sent_as_its_rows_and_never_replaced() {
    let mut h = Harness::new("|abc\ndef\nghi");
    h.keys("C-x Space C-f C-f C-n");
    h.execute("shell-command-on-region", &["sort"]);
    assert_eq!(asked(&h).1.input.as_deref(), Some("ab\nde"));
    let mut h = Harness::new("|abc\ndef\nghi");
    h.keys("C-x Space C-f C-f C-n C-u M-|").type_text("sort").keys("Enter");
    assert_eq!((h.message(), count(&h)), ("Not available for a rectangle", 0));
}

/// 出力が隣に出ても、検索や置き換えは、始めたペインで続く。
#[test]
fn output_shown_while_searching_does_not_take_over() {
    let mut h = Harness::new("|ab\nab\nab");
    h.execute("shell-command", &["dir"]);
    h.keys("C-s a b");
    let here = h.window();
    fine(&mut h, "one\ntwo\n");
    assert!(h.editor.is_searching());
    h.keys("C-s");
    assert_eq!((h.window(), h.state()), (here, "ab\nab|\nab".into()));
    h.keys("Enter M-<");
    h.execute("shell-command", &["dir"]);
    h.keys("M-% a b Enter x Enter y");
    fine(&mut h, "three\nfour\n");
    h.keys("y y");
    assert_eq!((h.window(), h.text()), (here, "x\nx\nx".into()));
}

/// 「止めて始め直すか」と尋ねている間に、前のものが終わることがある。`n` は、そのときも「動かさない」。
#[test]
fn refusing_to_start_again_runs_nothing_even_if_the_first_has_ended() {
    for answer in ["n", "y"] {
        for command in ["shell-command", "claude-cli", "codex-cli"] {
            let mut h = Harness::new("a|b");
            h.execute(command, &["one"]);
            h.command(command).type_text("two").keys("Enter");
            let prompt = h.editor.prompt().expect("question").0.to_owned();
            assert!(prompt.contains("still running"), "{command}: {prompt}");
            fine(&mut h, "done");
            h.keys(answer);
            assert_eq!(count(&h), if answer == "n" { 1 } else { 2 }, "{command} {answer}");
        }
    }
}
