//! 元: elecxzy `src/utils/shellCommandUtils.test.ts`

use constants::shell::ECHO_MAX_CHARS;
use shell::{End, Errors, Ran, Shown};

fn ran(output: &str, end: End) -> Ran {
    Ran { output: output.into(), errors: String::new(), end, is_cut: false }
}

fn fine(output: &str) -> Ran {
    ran(output, End::Exited(Some(0)))
}

fn show(ran: &Ran) -> (Option<String>, Option<String>) {
    let Shown { echo, text } = ran.show("Shell command", Errors::Always, 60);
    (echo, text)
}

fn echo(s: &str) -> (Option<String>, Option<String>) {
    (Some(s.into()), None)
}

#[test]
fn one_short_line_is_echoed() {
    assert_eq!(show(&fine("hello\r\n")), echo("hello"));
    assert_eq!(show(&fine("  indented \n\n")), echo("  indented"));
    assert_eq!(show(&fine("\r\n one\r\n")), echo(" one"));
    let longest = "あ".repeat(ECHO_MAX_CHARS);
    assert_eq!(show(&fine(&longest)), echo(&longest));
    assert_eq!(show(&ran("x", End::Exited(None))), echo("x"), "番号が無いだけでは失敗にしない");
}

#[test]
fn longer_output_goes_to_a_buffer() {
    assert_eq!(show(&fine("a\nb\n")), (None, Some("a\nb\n".into())));
    let long = "x".repeat(ECHO_MAX_CHARS + 1);
    assert_eq!(show(&fine(&long)), (None, Some(long + "\n")));
}

#[test]
fn failures_tell_the_code() {
    let failed = End::Exited(Some(3));
    assert_eq!(show(&fine(" \n")), echo("(Shell command succeeded with no output)"));
    assert_eq!(show(&ran("", failed)), echo("(Shell command failed with code 3)"));
    assert_eq!(show(&ran("no", failed)), echo("no (exit 3)"));
    assert_eq!(
        show(&ran("a\nb", failed)),
        (Some("Shell command exited with code 3".into()), Some("a\nb\n".into()))
    );
}

#[test]
fn what_arrived_before_the_time_ran_out_is_kept() {
    let told = "Shell command timed out after 60 sec";
    let text = "part\n\n[Command timed out after 60 sec]\n";
    assert_eq!(show(&ran("part", End::TimedOut)), (Some(told.into()), Some(text.into())));
    assert_eq!(show(&ran("", End::TimedOut)), echo(told));
    let cut = Ran { is_cut: true, ..fine("short") };
    let text = "short\n\n[Output truncated]\n";
    assert_eq!(show(&cut), (Some("Shell command: output truncated".into()), Some(text.into())));
    let both = Ran { is_cut: true, ..ran("x", End::TimedOut) };
    assert!(show(&both).1.is_some_and(|t| t.ends_with("60 sec]\n[Output truncated]\n")));
    assert_eq!(show(&ran("half\ndone", End::Stopped)), echo("Canceled"));
}

/// 元: elecxzy `electron/main/ShellCommandService.ipc.test.ts` の `stderrMode`
#[test]
fn progress_on_the_error_stream_is_dropped_only_from_answers() {
    let with = |output: &str, end| Ran { errors: "log\n".into(), ..ran(output, end) };
    let answered = with("answer", End::Exited(Some(0)));
    assert_eq!(answered.text(Errors::Always), "answer\nlog\n");
    assert_eq!(answered.text(Errors::OnFailure), "answer");
    for kept in [
        with("answer\n", End::Exited(Some(1))),
        with("answer\n", End::TimedOut),
        with("answer\n", End::Exited(None)),
    ] {
        assert_eq!(kept.text(Errors::OnFailure), "answer\nlog\n");
    }
    assert_eq!(with(" \n", End::Exited(Some(0))).text(Errors::OnFailure), " \nlog\n", "答えが無い");
}

#[test]
fn notices_after_the_output_was_used() {
    assert_eq!(fine("x").notice("Claude", 5), None);
    assert_eq!(ran("x", End::Exited(None)).notice("Claude", 5), None);
    let tell = |end| ran("x", end).notice("Claude", 5).unwrap_or_default();
    assert_eq!(tell(End::Exited(Some(2))), "Claude exited with code 2");
    assert_eq!(tell(End::TimedOut), "Claude timed out after 5 sec");
    assert_eq!(tell(End::Stopped), "Canceled");
    assert_eq!(tell(End::NotFound), "Command not found");
    assert_eq!(
        Ran { is_cut: true, ..fine("x") }.notice("Claude", 5).as_deref(),
        Some("Claude: output truncated")
    );
}

#[test]
fn only_a_whole_answer_may_replace_text() {
    assert!(fine("").is_whole());
    assert!(!Ran { is_cut: true, ..fine("x") }.is_whole());
    for end in [End::Exited(Some(1)), End::Exited(None), End::NotFound, End::TimedOut, End::Stopped] {
        assert!(!ran("x", end).is_whole(), "{end:?}");
    }
}
