//! `M-x shell`。元: elecxzy `src/keybinds/ShellCommands.test.ts`

use constants::shell::{HISTORY_MAX, KEEP_BYTES};
use editor::{Effect, Order, Reply, Request, Task};
use proptest::prelude::*;
use testkit::{Harness, root};

use super::is_canceled;

fn running(h: &Harness) -> Request {
    let start = h.effects.iter().rev().find_map(|effect| match effect {
        Effect::Start(request, Task::Shell { .. }) => Some(*request),
        _ => None,
    });
    start.expect("no shell")
}

fn starts(h: &Harness) -> usize {
    h.effects.iter().filter(|e| matches!(e, Effect::Start(_, Task::Shell { .. }))).count()
}

fn say(h: &mut Harness, text: &str) {
    let request = running(h);
    h.answer_to(request, Reply::Said(text.into()), false);
}

fn told(h: &Harness) -> Vec<Order> {
    let orders = h.effects.iter().filter_map(|effect| match effect {
        Effect::Tell(_, order) => Some(order.clone()),
        _ => None,
    });
    orders.collect()
}

fn lines(lines: &[&str]) -> Vec<Order> {
    lines.iter().map(|&line| Order::Line(line.into())).collect()
}

/// プロンプトの出たシェル。
fn shell() -> Harness {
    let mut h = Harness::default();
    h.open("sub/a.txt", "|");
    h.command("shell");
    say(&mut h, "hello\r\n$ ");
    h
}

#[test]
fn a_shell_starts_where_the_file_is_and_is_gone_back_to() {
    let mut h = shell();
    assert_eq!((h.editor.buffer().name.as_str(), h.state().as_str()), ("*shell*", "hello\n$ |"));
    let is_here =
        |e: &Effect| matches!(e, Effect::Start(_, Task::Shell { dir }) if *dir == root().join("sub"));
    assert!(h.effects.iter().any(is_here));
    h.execute("switch-to-buffer", &["a.txt"]).command("shell");
    assert_eq!((h.editor.buffer().name.as_str(), starts(&h)), ("*shell*", 1));
}

#[test]
fn a_line_is_sent_from_anywhere_in_it() {
    let mut h = shell();
    h.type_text("dir /b").keys("C-b C-b Enter");
    assert_eq!((told(&h), h.state().as_str()), (lines(&["dir /b"]), "hello\n$ dir /b\n|"));
    say(&mut h, "a.txt\r\n$ ");
    assert_eq!(h.state(), "hello\n$ dir /b\na.txt\n$ |");
    h.keys("Enter");
    assert_eq!(told(&h), lines(&["dir /b", ""]), "空の行も送る");
}

/// 打ちかけの行は、出力の後ろに残る。
#[test]
fn output_comes_before_what_is_being_typed() {
    let mut h = shell();
    h.type_text("abc").keys("C-b");
    say(&mut h, "Reply\r\n$ ");
    assert_eq!(h.state(), "hello\n$ Reply\n$ ab|c");
    h.keys("C-a");
    say(&mut h, "x");
    assert_eq!(h.state(), "hello\n$ Reply\n$ x|abc", "入力の頭にいるカーソルも");
    h.keys("Enter");
    assert_eq!(told(&h), lines(&["abc"]));
}

#[test]
fn a_cursor_that_reads_older_output_stays() {
    let mut h = shell();
    h.keys("M-<");
    say(&mut h, "more\r\n");
    assert_eq!(h.state(), "|hello\n$ more\n");
    // 前に出した行の続きが、書き直された
    say(&mut h, "10%\r20%");
    assert_eq!(h.state(), "|hello\n$ more\n20%");
}

#[test]
fn the_output_cannot_be_changed() {
    let mut h = shell();
    h.type_text("ab").keys("M-<").type_text("x");
    h.keys("C-x h C-w");
    h.keys("M-> Backspace Backspace Backspace");
    assert_eq!(h.text(), "hello\n$ ");
}

#[test]
fn the_start_of_the_line_is_the_start_of_the_input() {
    let mut h = shell();
    h.type_text("ab").keys("C-a");
    assert_eq!(h.state(), "hello\n$ |ab");
    h.keys("C-a");
    assert_eq!(h.state(), "hello\n|$ ab");
    h.keys("C-p C-e C-a");
    assert_eq!(h.state(), "|hello\n$ ab", "ほかの行では、いつもの行頭");
}

#[test]
fn sent_lines_are_brought_back() {
    let mut h = shell();
    h.keys("M-p");
    assert_eq!(h.message(), "No earlier line");
    for line in ["one", "two", "two", "", "  "] {
        h.type_text(line).keys("Enter");
    }
    let before = h.text();
    let is = |h: &Harness, line: &str| assert_eq!(h.text(), format!("{before}{line}"));
    h.type_text("dra").keys("M-p");
    is(&h, "two");
    say(&mut h, "");
    h.keys("M-p");
    is(&h, "one");
    h.keys("M-p");
    is(&h, "one");
    h.keys("M-n M-n");
    is(&h, "dra");
    h.keys("M-n");
    is(&h, "dra");
    h.keys("M-p Enter M-p");
    assert!(h.text().ends_with("two\ntwo"), "{}", h.text());
}

#[test]
fn only_so_many_lines_are_remembered() {
    let mut h = shell();
    for i in 0..HISTORY_MAX + 5 {
        h.type_text(&i.to_string()).keys("Enter");
    }
    (0..HISTORY_MAX + 5).for_each(|_| _ = h.keys("M-p"));
    assert!(h.text().ends_with("\n5"), "{}", &h.text()[h.text().len() - 20..]);
}

#[test]
fn a_shell_that_ended_is_started_again_in_its_buffer() {
    let mut h = shell();
    let request = running(&h);
    h.answer_to(request, Reply::Ended(Ok(())), true);
    assert_eq!(h.state(), "hello\n$ \nProcess finished\n|");
    h.type_text("x").keys("Enter");
    assert_eq!(h.message(), "No shell process: run M-x shell to start it again");
    assert_eq!(told(&h), []);
    h.command("shell");
    say(&mut h, "$ ");
    assert_eq!((starts(&h), h.text().as_str()), (2, "hello\n$ \nProcess finished\n$ x"));
    h.keys("Enter");
    assert_eq!(told(&h), lines(&["x"]));
}

#[test]
fn a_shell_that_cannot_start_tells_why() {
    let mut h = Harness::new("|");
    h.command("shell");
    let request = running(&h);
    h.answer_to(request, Reply::Ended(Err("no shell".into())), true);
    assert_eq!(h.message(), "no shell");
}

#[test]
fn closing_the_buffer_ends_the_shell() {
    let mut h = shell();
    let request = running(&h);
    h.execute("kill-buffer", &["*shell*"]).keys("y");
    assert!(is_canceled(&h, request));
    h.answer_to(request, Reply::Said("late".into()), false);
    h.command("shell");
    assert_eq!((h.text().as_str(), starts(&h)), ("", 2));
}

#[test]
fn an_interrupt_keeps_the_shell() {
    let mut h = shell();
    h.type_text("ping").keys("Enter C-c C-c");
    assert_eq!(told(&h), [Order::Line("ping".into()), Order::Interrupt]);
    say(&mut h, "^C\r\n$ ");
    h.type_text("dir").keys("Enter");
    assert_eq!((told(&h).len(), starts(&h)), (3, 1));
}

/// 合図を聞かないものは、シェルごと始め直す。
#[test]
fn a_second_interrupt_without_an_answer_restarts_the_shell() {
    let mut h = shell();
    let old = running(&h);
    h.type_text("ty").keys("C-c C-c");
    h.keys("C-c C-c");
    assert!(is_canceled(&h, old));
    assert_eq!((starts(&h), h.state().as_str()), (2, "hello\n$ \n^C\nty|"));
    h.answer_to(old, Reply::Ended(Ok(())), true);
    say(&mut h, "$ ");
    assert_eq!(h.text(), "hello\n$ \n^C\n$ ty");
}

#[test]
fn a_shell_killed_by_the_interrupt_is_started_again() {
    let mut h = shell();
    let old = running(&h);
    h.keys("C-c C-c");
    h.answer_to(old, Reply::Ended(Ok(())), true);
    assert_eq!((starts(&h), h.text().as_str()), (2, "hello\n$ \n^C\n"));
}

#[test]
fn the_commands_are_only_for_the_shell() {
    let mut h = shell();
    h.open("b.txt", "a|b");
    for name in
        ["shell-send-input", "shell-bol", "shell-previous-input", "shell-next-input", "shell-interrupt"]
    {
        h.command(name);
        assert_eq!((h.message(), h.state().as_str()), ("Not in a shell buffer", "a|b"), "{name}");
    }
}

/// 書き出したら、ただのファイル。動いていたシェルは終わり、次は新しいものを開く。
#[test]
fn writing_it_to_a_file_lets_the_shell_go() {
    let mut h = shell();
    let old = running(&h);
    h.execute("write-file", &["log.txt"]).keys("y");
    assert_eq!((h.editor.buffer().name.as_str(), h.disk("sub/log.txt")), ("log.txt", "hello\n$ "));
    assert!(is_canceled(&h, old));
    h.answer_to(old, Reply::Said("\rlate".into()), false);
    assert_eq!(h.text(), "hello\n$ ");
    h.keys("M-<").type_text("x");
    assert_eq!(h.text(), "xhello\n$ ");
    h.command("shell");
    assert_eq!((h.editor.buffer().name.as_str(), starts(&h)), ("*shell*", 2));
}

#[test]
fn a_quoted_character_is_refused_at_once() {
    let mut h = shell();
    h.keys("M-< C-q C-a");
    assert_eq!((h.message(), h.text().as_str()), ("Text is read-only", "hello\n$ "));
    h.keys("M->");
    assert_eq!(h.message(), "", "次のコマンドのせいにしない");
}

/// 前のシェルが、指示の途中で終わった。
#[test]
fn a_broken_order_does_not_reach_the_next_shell() {
    for broken in ["\u{1b}", "\u{1b}[3", "\u{1b}(", "\u{1b}]title"] {
        let mut h = shell();
        say(&mut h, broken);
        let request = running(&h);
        h.answer_to(request, Reply::Ended(Ok(())), true);
        h.command("shell");
        say(&mut h, "new");
        assert_eq!(h.text(), "hello\n$ \nProcess finished\nnew", "{broken:?}");
    }
}

#[test]
fn both_panes_follow_the_output() {
    let mut h = shell();
    h.keys("C-x 3 M-<");
    let cursors = |h: &Harness| -> Vec<usize> {
        let windows = h.editor.windows();
        windows.ids().iter().filter_map(|id| Some(windows.view(*id)?.cursor())).collect()
    };
    say(&mut h, "x\r\n$ ");
    let end = h.text().len();
    let mut at = cursors(&h);
    at.sort_unstable();
    assert_eq!(at, [0, end]);
}

#[test]
fn endless_output_loses_its_oldest_lines() {
    let mut h = shell();
    h.type_text("typed");
    let chunk = "0123456\n".repeat(KEEP_BYTES / 16);
    (0..5).for_each(|_| say(&mut h, &chunk));
    let text = h.text();
    assert!(text.len() <= KEEP_BYTES * 2 && text.len() >= KEEP_BYTES, "{}", text.len());
    assert!(text.starts_with("0123456\n") && text.ends_with("\ntyped"));
    assert_eq!(h.editor.view().cursor(), text.len());
    h.keys("M-<").type_text("x");
    assert_eq!(h.text().len(), text.len(), "残りは守られたまま");
}

/// 改行の無い出力も、いつまでもは溜めない。
#[test]
fn endless_output_without_line_breaks_is_cut_too() {
    let mut h = shell();
    h.type_text("typed");
    let chunk = "あいうえ".repeat(KEEP_BYTES / 48);
    (0..12).for_each(|_| say(&mut h, &chunk));
    let text = h.text();
    assert!(text.len() <= KEEP_BYTES * 2 + chunk.len() && text.len() >= KEEP_BYTES, "{}", text.len());
    assert!(text.ends_with("いうえtyped"));
    say(&mut h, "\r\nnext\r\n");
    assert!(h.text().ends_with("いうえ\nnext\ntyped"));
}

proptest! {
    /// 何が届き何を打っても、出力は書き換わらず、打ちかけの行は終わりに残る。
    #[test]
    fn typing_and_output_do_not_mix(steps in proptest::collection::vec((any::<bool>(), "[a-c]{0,3}\n?"), 0..30)) {
        let mut h = shell();
        let (mut output, mut typed) = ("hello\n$ ".to_owned(), String::new());
        for (is_output, text) in steps {
            if is_output {
                say(&mut h, &text);
                output.push_str(&text);
            } else {
                h.type_text(text.trim_end()).keys("M->");
                typed.push_str(text.trim_end());
            }
            prop_assert_eq!(h.text(), format!("{output}{typed}"));
        }
    }
}

/// 裏から届いた編集も、断ったらその場で知らせる。残すと、次の入力のせいになる。
#[test]
fn inserting_a_file_into_the_output_is_refused_at_once() {
    let mut h = shell();
    h.write("in.txt", "new");
    h.keys("M-<").execute("insert-file", &[&root().join("in.txt").to_string_lossy()]);
    assert_eq!((h.message(), h.text().as_str()), ("Text is read-only", "hello\n$ "));
    assert_eq!(h.keys("C-n").message(), "");
}

/// 閉じると、動いているものも終わる。保存していないものと同じに、尋ねてから閉じる。
#[test]
fn closing_a_running_shell_is_asked_about() {
    for command in ["kill-buffer", "kill-buffer-and-window"] {
        let mut h = Harness::new("a|b");
        h.command("shell");
        say(&mut h, "$ ");
        h.command(command);
        if command == "kill-buffer" {
            h.keys("Enter");
        }
        let prompt = h.editor.prompt().expect("question").0.to_owned();
        assert_eq!(prompt, "Buffer *shell* has a running process; kill it? (y or n) ", "{command}");
        h.keys("n");
        assert_eq!(h.editor.buffer().name, "*shell*", "{command}");
        h.execute(command, &["*shell*"]).keys("y");
        assert_ne!(h.editor.buffer().name, "*shell*", "{command}");
    }
}

#[test]
fn closing_a_shell_that_has_ended_is_not() {
    let mut h = Harness::new("a|b");
    h.command("shell");
    let request = running(&h);
    h.answer_to(request, Reply::Ended(Ok(())), true);
    h.keys("C-x k Enter");
    assert!(h.editor.prompt().is_none());
    assert_ne!(h.editor.buffer().name, "*shell*");
}

/// 断られた置き換えは、数えない。次の一致の場所も、動いたことにしない。
#[test]
fn a_refused_replacement_moves_nothing() {
    for (answers, text) in [("y y y y", "a a\n$ long long b"), ("n n !", "a a\n$ long long b")] {
        let mut h = Harness::new("|");
        h.command("shell");
        say(&mut h, "a a\n$ ");
        h.type_text("a a b").keys("M-< M-%").type_text("a").keys("Enter").type_text("long").keys("Enter");
        for answer in answers.split(' ') {
            h.keys(answer);
        }
        assert_eq!(h.text(), text, "{answers}");
        assert!(!h.editor.is_searching());
        assert_eq!(h.message(), "Replaced 2 occurrences", "{answers}");
    }
}

/// OS の画面で選ぶ保存も同じ。
#[test]
fn choosing_a_file_for_a_running_shell_is_asked_about() {
    let mut h = shell();
    h.command("write-file-dialog");
    assert!(h.editor.prompt().expect("question").0.contains("has a running process"));
    h.keys("n");
    assert!(!h.effects.iter().any(|e| matches!(e, Effect::Choose(..))));
    h.command("write-file-dialog").keys("y");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Choose(..))));
}

/// 書き出すと、ただのファイルになる。動いているものが終わるので、尋ねる。
#[test]
fn writing_a_running_shell_to_a_file_is_asked_about() {
    for command in ["write-file", "save-buffer"] {
        let mut h = shell();
        for (answer, is_ended) in [("n", false), ("y", true)] {
            h.command(command).type_text("out.txt").keys("Enter");
            let prompt = h.editor.prompt().expect("question").0.to_owned();
            assert!(prompt.contains("has a running process"), "{prompt}");
            h.keys(answer);
            assert_eq!(h.editor.buffer().name == "out.txt", is_ended, "{command} {answer}");
            let request = running(&h);
            assert_eq!(is_canceled(&h, request), is_ended, "{command} {answer}");
        }
    }
}
