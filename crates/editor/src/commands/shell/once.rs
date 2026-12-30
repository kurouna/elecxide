//! 1 度だけ動かして、終わるのを待つ。待つ間も編集でき、`C-g` でやめられる。

use std::ops::Range;

use ::shell::{End, Errors};
use constants::shell::{COMMAND_MAX_CHARS, TICK};
use settings::Settings;
use text::Text;

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source};
use crate::commands::{PREFIX_EDITS, REGION};
use crate::commands::{PROTECTED, READ_ONLY, prompt};
use crate::editor::Editor;
use crate::event::{Reply, Request, RunRequest, Task};
use crate::input::keymap::Layer;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::doc::Doc;
use crate::model::language::Language;
use crate::model::marker::Span;
use crate::model::view::View;
use crate::outside::files::Pane;
use crate::outside::jobs::Answer;

pub(in crate::commands) const LAYER: Layer = Layer("output");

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
    /// 待っている間に出す文。
    label: String,
    waited: u64,
    seconds: usize,
    /// 答えを入れる所。無ければ、答えを見せる。
    target: Option<Place>,
}

/// 答えと入れ替える所。待つ間の編集に付いて動く。
#[derive(Debug)]
struct Place {
    buffer: BufferId,
    span: Span,
    /// 頼んだときの文字。変わっていれば、入れ替えない。
    before: String,
}

#[derive(Debug, Default)]
pub(crate) struct Runs {
    running: Vec<Run>,
    /// 経った秒数を出し直すのを待っている。
    tick: Option<Request>,
    /// 最後に出した文。ほかの知らせを消さない。
    shown: String,
}

impl Runs {
    fn find(&self, program: &'static Program) -> Option<&Run> {
        self.running.iter().find(|r| std::ptr::eq(r.program, program))
    }
}

/// 同じ種類のものが動いていれば、やめて始め直すかを尋ねる。
pub(super) const fn restart(label: fn(&Ask<'_>) -> String, needed: fn(&Ask<'_>) -> bool) -> ArgSpec {
    prompt::yes_or_no(label).needed(needed)
}

pub(super) fn is_running(editor: &Editor, program: &'static Program) -> bool {
    editor.features.runs.find(program).is_some()
}

pub(super) fn ask_restart(program: &'static Program) -> String {
    format!("{} is still running: cancel it and start again? (y or n) ", program.name)
}

const ARGS: &[ArgSpec] = &[
    ArgSpec::new(Source::Text("shell-command"), |ask| {
        let on_region = if ask.command.name == ON_REGION { " on region" } else { "" };
        format!("Shell command{on_region}: ")
    })
    .check(|_, typed| checked(&typed)),
    restart(|_| ask_restart(&SHELL), |ask| is_running(ask.editor, &SHELL)),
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
    let input = sends.then(|| c.editor.buffer().text().slice(range.clone()).into_owned());
    let label = format!("Running: {line}");
    run(c, &SHELL, Asked { line, input, label, restarts: c.arg(1) == "y", range })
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
    /// 動いているものをやめてよいと答えた。
    pub restarts: bool,
    /// 前置引数を付けたとき、答えと入れ替える範囲。
    pub range: Range<usize>,
}

pub(super) fn run(c: &mut Context<'_>, program: &'static Program, asked: Asked) -> CommandResult {
    let e = &mut *c.editor;
    if let Some(old) = e.features.runs.find(program).map(|run| run.request) {
        if !asked.restarts {
            return Ok(());
        }
        e.cancel(old);
        e.features.runs.running.retain(|run| run.request != old);
    }
    let line = checked(&asked.line)?;
    let dir = e.base_dir();
    let seconds = (program.seconds)(e.settings());
    let id = e.view().buffer;
    let target = e.buffers.get_mut(id).filter(|_| c.prefix.is_some()).map(|buffer| Place {
        buffer: id,
        before: buffer.text().slice(asked.range.clone()).into_owned(),
        span: buffer.span(asked.range),
    });
    let is_from_path = program.setting.is_some();
    let task = Task::Run(RunRequest { line, dir, input: asked.input, seconds, is_from_path });
    let request = e.start_awaited(task, |e, answer, _| e.ran(answer), Editor::run_quit);
    e.features.runs.running.push(Run { request, program, label: asked.label, waited: 0, seconds, target });
    e.show_waiting();
    e.tick();
    Ok(())
}

impl Editor {
    fn show_waiting(&mut self) {
        let Some(run) = self.features.runs.running.last() else { return };
        let seconds = if run.waited > 0 { format!(" {}s", run.waited) } else { String::new() };
        let shown = format!("{}…{seconds} (C-g to cancel)", run.label);
        self.echo(shown.clone());
        self.features.runs.shown = shown;
    }

    fn tick(&mut self) {
        if self.features.runs.tick.is_some() || self.features.runs.running.is_empty() {
            return;
        }
        let tick = self.wait(TICK, |e, _, _| {
            e.features.runs.tick = None;
            e.features.runs.running.iter_mut().for_each(|run| run.waited += 1);
            // 待つ間に使う人が見ているものは、消さない
            if e.message().is_none_or(|message| message == e.features.runs.shown) {
                e.show_waiting();
            }
            e.tick();
        });
        self.features.runs.tick = Some(tick);
    }

    /// 動いていたものを外す。もう無ければ、秒数を出し直すのもやめる。
    fn take_run(&mut self, request: Request) -> Option<Run> {
        let runs = &mut self.features.runs;
        let at = runs.running.iter().position(|run| run.request == request)?;
        let run = runs.running.remove(at);
        if let Some(tick) = runs.tick.take_if(|_| runs.running.is_empty()) {
            self.cancel(tick);
        }
        Some(run)
    }

    fn run_quit(&mut self, request: Request) {
        self.take_run(request);
    }

    fn ran(&mut self, answer: Answer) {
        let Some(run) = self.take_run(answer.request) else { return };
        let ran = match answer.reply {
            Reply::Ran(Ok(ran)) => ran,
            Reply::Ran(Err(reason)) => return self.echo(reason),
            _ => return,
        };
        let Program { name, output, errors, setting, .. } = *run.program;
        if let (End::NotFound, Some(setting)) = (ran.end, setting) {
            return self.echo(format!("{name} CLI not found: check PATH or {setting}"));
        }
        if let Some(place) = run.target.filter(|_| ran.is_whole()) {
            match self.fill_in(&place, &ran.output, run.program) {
                Ok(()) => {
                    let said =
                        ran.errors.lines().find(|line| errors == Errors::Always && !line.trim().is_empty());
                    let said = said.map(|line| format!(" ({line})")).unwrap_or_default();
                    self.echo(format!("{name}: inserted{said}"));
                }
                Err(reason) => {
                    // 待って得た答えを捨てない
                    self.show_output(run.program, ran.text(errors));
                    self.echo(format!("{reason}: shown in {output}"));
                }
            }
            return;
        }
        let shown = ran.show(name, errors, run.seconds);
        if let Some(text) = shown.text {
            self.show_output(run.program, text);
        }
        self.echo(shown.echo.unwrap_or_else(|| format!("{name}: shown in {output}")));
    }

    fn show_output(&mut self, program: &Program, text: String) {
        let is_old = |b: &Buffer| b.kind == BufferKind::Listing && b.name == program.output;
        let id = self.buffers.find(is_old);
        let id =
            id.unwrap_or_else(|| self.buffers.add(Buffer::listing(program.output, self.env.line_ending)));
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        let encoding = buffer.encoding.clone();
        buffer.reset(text, encoding);
        buffer.set_language(Language::named(program.language));
        (buffer.layer, buffer.truncate_lines, buffer.last_point) = (Some(LAYER), None, 0);
        self.windows.restart(id, &self.buffers[id]);
        self.visit(id, Pane::Beside { stay: true }, None);
    }

    /// 頼んだ所の文字が変わっていなければ、答えと入れ替える。1 回の undo で戻る。
    fn fill_in(&mut self, place: &Place, output: &str, program: &Program) -> CommandResult {
        let is_shown = self.windows.target_view().buffer == place.buffer;
        let window = self.windows.target();
        let buffer = self.buffers.get_mut(place.buffer).ok_or("The buffer is gone")?;
        let range = place.span.range();
        if buffer.read_only {
            return Err(READ_ONLY.into());
        }
        if buffer.text().slice(range.clone()) != place.before {
            return Err("The text has changed meanwhile".into());
        }
        let is_agent = program.setting.is_some();
        let text = if is_agent { answer(output, buffer.text(), &range) } else { output.to_owned() };
        if is_agent && text.is_empty() {
            return Err("The answer is empty".into());
        }
        let mut other = View::new(place.buffer, buffer);
        let view = self.windows.view_mut(window).filter(|_| is_shown).unwrap_or(&mut other);
        view.catch_up(buffer);
        let mut doc = Doc { buffer, view };
        // ほかの所を書いているなら、そこに居てもらう
        let was_here = (range.start..=range.end).contains(&doc.cursor());
        let cursor = doc.cursor();
        doc.break_undo();
        let inserted = doc.replace_span(range, &text, cursor);
        doc.break_undo();
        if doc.buffer.take_refusal() {
            return Err(PROTECTED.into());
        }
        let inserted = inserted.range();
        let at = match cursor {
            _ if was_here => inserted.end,
            before if before < inserted.start => before,
            after => after + inserted.len() - place.before.len(),
        };
        doc.set_cursor(at);
        if is_shown && was_here {
            self.display.reveals.push(window);
        }
        Ok(())
    }
}

/// AI の答えは、終わりの空白がまちまちなので落とす。行を分けないなら改行で終え、カーソルを次の行に置く。
fn answer(text: &str, buffer: &Text, range: &Range<usize>) -> String {
    let answer = text.trim_end();
    let ends_line = range.is_empty() || buffer.line_range(buffer.line_of(range.end)).end == range.end;
    if ends_line && !answer.is_empty() { format!("{answer}\n") } else { answer.to_owned() }
}
