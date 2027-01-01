//! 1 度だけ動かして、終わるのを待つ。待つ間も編集でき、`C-g` でやめられる。

use std::ops::Range;

use ::shell::{End, Errors};
use constants::shell::COMMAND_MAX_CHARS;
use settings::Settings;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::commands::answer::Place;
use crate::commands::text::rectangle;
use crate::commands::{PREFIX_EDITS, REGION, prompt};
use crate::editor::Editor;
use crate::event::{Reply, Request, RunRequest, Task};
use crate::outside::jobs::Answer;

/// 動かすものの種類。同じ種類のものは、答えを出す所が同じなので、同時には 1 つだけ動かす。
#[derive(Debug)]
pub(super) struct Program {
    pub name: &'static str,
    /// 答えを出すバッファと、その言語。
    pub output: &'static str,
    pub language: &'static str,
    pub errors: Errors,
    /// 待つ時間 (秒)。
    pub seconds: fn(&Settings) -> usize,
    /// 見つからないときに直す設定。使う人が打った行なら `None`。
    pub setting: Option<&'static str>,
}

static SHELL: Program = Program {
    name: "Shell command",
    output: "*Shell Command Output*",
    language: "Text",
    errors: Errors::Always,
    seconds: |s| s.shell_timeout,
    setting: None,
};

/// 動いているもの。
#[derive(Debug)]
struct Run {
    request: Request,
    program: &'static Program,
    seconds: usize,
    /// 答えを入れる所。無ければ、答えを見せる。
    target: Option<Place>,
}

#[derive(Debug, Default)]
pub(crate) struct Runs {
    running: Vec<Run>,
}

impl Runs {
    fn find(&self, program: &'static Program) -> Option<&Run> {
        self.running.iter().find(|r| std::ptr::eq(r.program, program))
    }
}

pub(super) fn is_running(editor: &Editor, program: &'static Program) -> bool {
    editor.features.runs.find(program).is_some()
}

pub(super) fn ask_restart(program: &'static Program) -> String {
    prompt::ask_restart(program.name)
}

const ARGS: &[ArgSpec] = &[
    ArgSpec::new(Source::Text("shell-command"), |ask| {
        let on_region = if ask.command.name == ON_REGION { " on region" } else { "" };
        format!("Shell command{on_region}: ")
    })
    .check(|_, typed| checked(&typed)),
    prompt::yes_or_no(|_| ask_restart(&SHELL)).needed(|ask| is_running(ask.editor, &SHELL)),
];

const ON_REGION: &str = "shell-command-on-region";

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("shell-command", "Run a shell command and show its output", PREFIX_EDITS, |c| {
        let at = c.editor.pane().cursor();
        shell_command(c, at..at, false)
    })
    .args(ARGS),
    CommandSpec::new(
        ON_REGION,
        "Run a shell command with the region as its input",
        PREFIX_EDITS.union(REGION),
        |c| {
            let region = c.editor.pane().region().ok_or(crate::commands::NO_REGION)?;
            shell_command(c, region, true)
        },
    )
    .args(ARGS),
];

fn shell_command(c: &mut Context<'_>, range: Range<usize>, sends: bool) -> CommandResult {
    let line = checked(c.arg(0))?;
    let input = if sends { Some(c.editor.chosen(c.editor.view())?) } else { None };
    let label = format!("Running: {line}");
    run(c, &SHELL, Asked { line, input, label, restarts: c.arg(1).to_owned(), range })
}

/// 1 行として読まれるものだけを通す。改行や制御文字があると、打ったつもりの無い行まで実行されうる。
fn checked(line: &str) -> Result<String, String> {
    let line = line.trim();
    if line.is_empty() {
        return Err("Type a command".into());
    }
    if line.chars().any(char::is_control) {
        return Err("A command is one line of ordinary characters".into());
    }
    if line.chars().count() > COMMAND_MAX_CHARS {
        return Err(format!("A command is at most {COMMAND_MAX_CHARS} characters"));
    }
    Ok(line.to_owned())
}

/// 頼まれたこと。
pub(super) struct Asked {
    pub line: String,
    pub input: Option<String>,
    pub label: String,
    /// 動いているものをやめて始め直すか。尋ねていなければ空。
    pub restarts: String,
    /// 前置引数を付けたとき、答えと入れ替える範囲。
    pub range: Range<usize>,
}

pub(super) fn run(c: &mut Context<'_>, program: &'static Program, asked: Asked) -> CommandResult {
    // 尋ねている間に前のものが終わっていても、`n` なら動かさない
    if asked.restarts == "n" {
        return Ok(());
    }
    let replaces = c.prefix.is_some();
    let e = &mut *c.editor;
    if replaces {
        rectangle::refuse(e.view())?;
    }
    // 替わりを始められないなら、動いているものは止めない
    let line = checked(&asked.line)?;
    if let Some(old) = e.features.runs.find(program).map(|run| run.request) {
        if asked.restarts != "y" {
            return Err(format!("{} is still running", program.name));
        }
        e.run_quit(old);
    }
    let dir = e.base_dir();
    let seconds = (program.seconds)(e.settings());
    let target = if replaces { e.place(asked.range, false) } else { None };
    let is_from_path = program.setting.is_some();
    let task = Task::Run(RunRequest { line, dir, input: asked.input, seconds, is_from_path });
    let request = e.start_awaited(task, |e, answer, _| e.ran(answer), Editor::run_quit);
    e.features.runs.running.push(Run { request, program, seconds, target });
    e.begin_waiting(request, asked.label);
    Ok(())
}

impl Editor {
    fn take_run(&mut self, request: Request) -> Option<Run> {
        let runs = &mut self.features.runs.running;
        let at = runs.iter().position(|run| run.request == request)?;
        let run = runs.remove(at);
        self.end_waiting(request);
        Some(run)
    }

    fn run_quit(&mut self, request: Request) {
        self.cancel(request);
        self.take_run(request);
    }

    fn ran(&mut self, answer: Answer) {
        let Some(run) = self.take_run(answer.request) else { return };
        let ran = match answer.reply {
            Reply::Ran(Ok(ran)) => ran,
            Reply::Ran(Err(reason)) => return self.echo(reason),
            _ => return,
        };
        let Program { name, output, language, errors, setting, .. } = *run.program;
        if let (End::NotFound, Some(setting)) = (ran.end, setting) {
            return self.echo(format!("{name} CLI not found: check PATH or {setting}"));
        }
        if let Some(place) = run.target.filter(|_| ran.is_whole()) {
            let text =
                if setting.is_some() { trimmed(&ran.output, &place.before) } else { Ok(ran.output.clone()) };
            match text.and_then(|text| self.fill_in(&place, &text)) {
                Ok(()) => {
                    let said =
                        ran.errors.lines().find(|line| errors == Errors::Always && !line.trim().is_empty());
                    let said = said.map(|line| format!(" ({line})")).unwrap_or_default();
                    self.echo(format!("{name}: inserted{said}"));
                }
                Err(reason) => {
                    // 待って得た答えを捨てない
                    self.show_output(output, language, ran.text(errors));
                    self.echo(format!("{reason}: shown in {output}"));
                }
            }
            return;
        }
        let shown = ran.show(name, errors, run.seconds);
        if let Some(text) = shown.text {
            self.show_output(output, language, text);
        }
        self.echo(shown.echo.unwrap_or_else(|| format!("{name}: shown in {output}")));
    }
}

/// AI の答えは、終わりの空白がまちまちなので落とし、入れ替える文字と同じ終わり方にする。差し込むだけなら、次の行から続ける。
fn trimmed(text: &str, before: &str) -> Result<String, String> {
    let answer = text.trim_end();
    if answer.is_empty() {
        return Err("The answer is empty".into());
    }
    let ends_line = before.is_empty() || before.ends_with('\n');
    Ok(if ends_line { format!("{answer}\n") } else { answer.to_owned() })
}
