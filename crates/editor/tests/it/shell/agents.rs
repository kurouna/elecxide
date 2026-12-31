//! AI の CLI。元: elecxzy `src/keybinds/AiCliCommands.test.ts`

use settings::Settings;
use shell::{End, Ran};
use testkit::{Harness, root};

use super::{asked, buffer, count, fine, finish, output, ran};

fn ask(h: &mut Harness, command: &str, instruction: &str) {
    h.command(command).type_text(instruction).keys("Enter");
}

/// 答えを、選んだ文字と入れ替えるよう頼む。
fn ask_to_replace(h: &mut Harness, instruction: &str) {
    h.keys("C-u M-x").type_text("claude-cli").keys("Enter").type_text(instruction).keys("Enter");
}

#[test]
fn each_command_starts_its_own_program() {
    let standard = Settings::default();
    for (command, line, name) in [
        ("claude-cli", "claude -p", "Claude"),
        ("antigravity-cli", "agy", "Antigravity"),
        ("agy-cli", "agy", "Antigravity"),
        ("codex-cli", "codex exec --skip-git-repo-check -", "Codex"),
    ] {
        let mut h = Harness::default();
        h.open("sub/a.rs", "|");
        ask(&mut h, command, "hi");
        let run = asked(&h).1;
        assert_eq!((run.line.as_str(), run.input.as_deref()), (line, Some("hi")));
        assert_eq!((run.dir, run.seconds), (root().join("sub"), standard.agent_timeout));
        assert!(run.is_from_path, "開いているフォルダにある同じ名前のものを動かさない");
        assert_eq!(h.message(), format!("Asking {name}… (C-g to cancel)"));
        fine(&mut h, "# a\nb\n");
        assert_eq!(buffer(&h, &format!("*{name} Output*")).as_deref(), Some("# a\nb\n"));
        let language = output(&h, &format!("*{name} Output*")).map(|b| b.language.name);
        assert_eq!(language, Some("Markdown"));
    }
}

#[test]
fn the_line_and_the_time_come_from_the_settings() {
    let settings =
        |line: &str| Settings { claude_command: line.into(), agent_timeout: 9, ..Settings::default() };
    for (set, used) in [("claude -p --model x", "claude -p --model x"), ("  ", "claude -p")] {
        let mut h = Harness::with_settings(settings(set));
        ask(&mut h, "claude-cli", "hi");
        assert_eq!((asked(&h).1.line.as_str(), asked(&h).1.seconds), (used, 9));
    }
}

/// 本文に何が書いてあっても、シェルには読ませない。
#[test]
fn the_region_goes_with_the_instruction() {
    let mut h = Harness::default();
    h.open("a.rs", "¦fn a() {}\n\"& del\"|");
    ask(&mut h, "claude-cli", "explain");
    let run = asked(&h).1;
    assert_eq!(run.line, "claude -p");
    assert_eq!(run.input.as_deref(), Some("explain\n\n```rust\nfn a() {}\n\"& del\"\n```\n"));
    fine(&mut h, "ok");
    assert_eq!(h.message(), "ok");

    ask(&mut h, "claude-cli", "");
    assert_eq!(asked(&h).1.input.as_deref(), Some("fn a() {}\n\"& del\""), "選んだ文字が指示になる");
}

#[test]
fn nothing_is_sent_without_words_or_after_quitting() {
    let mut h = Harness::new("ab|");
    ask(&mut h, "claude-cli", "");
    h.keys("C-g");
    h.execute("claude-cli", &[" "]);
    let mut selected = Harness::new("¦ab|");
    selected.command("claude-cli").keys("C-g");
    assert_eq!((count(&h), count(&selected)), (0, 0));
}

#[test]
fn an_answer_takes_the_place_of_the_region() {
    for (text, answer, after) in [
        ("say ¦ab| now", "X\n\n", "say X| now"),
        ("say ¦ab|\ncd", "X\n", "say X|\ncd"),
        ("¦ab\n|cd", "X", "X\n|cd"),
        ("ab|cd", "X\nY", "abX\nY\n|cd"),
    ] {
        let mut h = Harness::new(text);
        ask_to_replace(&mut h, "go");
        fine(&mut h, answer);
        assert_eq!((h.state().replace('¦', "").as_str(), h.message()), (after, "Claude: inserted"));
    }
}

/// 答えが無いのに、選んだ文字を消さない。
#[test]
fn an_empty_or_failed_answer_leaves_the_text() {
    for bad in [ran(" \n", End::Exited(Some(0))), ran("limit", End::Exited(Some(1))), ran("", End::NotFound)]
    {
        let mut h = Harness::new("¦ab|");
        ask_to_replace(&mut h, "go");
        finish(&mut h, bad);
        assert_eq!(h.text(), "ab");
    }
}

#[test]
fn a_missing_program_names_the_setting() {
    for (command, name, key) in
        [("claude-cli", "Claude", "claudeCliCommand"), ("codex-cli", "Codex", "codexCliCommand")]
    {
        let mut h = Harness::new("|");
        ask(&mut h, command, "go");
        finish(&mut h, ran("not found\nreally", End::NotFound));
        assert_eq!(h.message(), format!("{name} CLI not found: check PATH or {key}"));
        assert_eq!(h.editor.windows().ids().len(), 1);
    }
}

#[test]
fn progress_that_codex_writes_is_not_an_answer() {
    for (command, shown) in [("codex-cli", "ok"), ("claude-cli", "")] {
        let mut h = Harness::new("|");
        ask(&mut h, command, "go");
        finish(&mut h, Ran { errors: "thinking\n".into(), ..ran("ok", End::Exited(Some(0))) });
        assert_eq!(h.message() == "ok", shown == "ok", "{command}: {}", h.message());
    }
}

#[test]
fn a_long_region_is_confirmed() {
    let start = |max| {
        let mut h = Harness::with_settings(Settings { agent_confirm_chars: max, ..Settings::default() });
        h.open("a.txt", "¦あいう|");
        ask(&mut h, "claude-cli", "go");
        h
    };
    let mut h = start(2);
    assert_eq!(count(&h), 0);
    h.type_text("n");
    assert_eq!(count(&h), 0);
    ask(&mut h, "claude-cli", "go");
    h.type_text("y");
    assert_eq!(count(&h), 1);
    ask(&mut h, "claude-cli", "go");
    h.type_text("yn");
    assert_eq!(count(&h), 1, "動いているものをやめるかも尋ねる");
    let mut h2 = start(2);
    h2.keys("C-g");
    assert_eq!((count(&h2), count(&start(3)), count(&start(0))), (0, 1, 1));
}

/// 答えを出す所が違えば、同時に尋ねられる。
#[test]
fn different_programs_run_side_by_side() {
    let mut h = Harness::new("|");
    ask(&mut h, "claude-cli", "go");
    let first = asked(&h).0;
    ask(&mut h, "codex-cli", "go");
    assert_eq!(count(&h), 2);
    fine(&mut h, "codex");
    h.elapse();
    assert!(h.message() == "codex", "{}", h.message());
    h.answer_to(first, editor::Reply::Ran(Ok(ran("claude", End::Exited(Some(0))))), true);
    assert_eq!(h.message(), "claude");
}

#[test]
fn a_read_only_text_may_be_asked_about() {
    let mut h = Harness::new("¦ab|");
    h.command("read-only-mode");
    h.keys("C-u M-x").type_text("claude-cli").keys("Enter");
    assert_eq!(h.message(), "Buffer is read-only");
    ask(&mut h, "claude-cli", "go");
    assert_eq!(count(&h), 1);
}

/// 替わりを始められないなら、動いているものは止めない。
#[test]
fn a_bad_command_does_not_end_the_running_one() {
    let mut h = Harness::new("a|");
    ask(&mut h, "claude-cli", "one");
    let first = asked(&h).0;
    h.editor.configure(Settings { claude_command: "claude\u{7}".into(), ..Settings::default() });
    ask(&mut h, "claude-cli", "two");
    h.type_text("y");
    assert_eq!(h.message(), "A command is one line of ordinary characters");
    assert_eq!((count(&h), super::is_canceled(&h, first)), (1, false));
}
