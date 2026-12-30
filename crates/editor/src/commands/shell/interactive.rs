//! 対話するシェル。バッファの終わりに打った行を送り、出力を同じバッファに書き足す。
//!
//! 出力の範囲は書き換えられない。その終わりが、入力の始まり。

use ::shell::{Added, Incoming};
use constants::shell::{HISTORY_MAX, KEEP_BYTES};

use crate::command::{CommandResult, CommandSpec, Context, Traits};
use crate::commands::LAYOUT;
use crate::editor::Editor;
use crate::event::{Effect, Order, Reply, Request, Task};
use crate::input::keymap::Layer;
use crate::model::buffer::{Buffer, BufferId};
use crate::model::undo::EditKind;
use crate::outside::files::Pane;
use crate::outside::jobs::Answer;

pub(in crate::commands) const LAYER: Layer = Layer("shell");

const NAME: &str = "*shell*";
const NOT_RUNNING: &str = "No shell process: run M-x shell to start it again";
/// シェルのバッファのキーからだけ使う。
const KEY_ONLY: Traits = Traits::INTERNAL;
const INTERRUPT: &str = "shell-interrupt";

/// モードラインに出す操作。
const ACTIONS: &[(&str, &str)] = &[("shell-send-input", "Send"), (INTERRUPT, "Interrupt")];

/// 開いているシェル。
#[derive(Debug)]
pub(crate) struct Shell {
    buffer: BufferId,
    /// 動いていなければ `None`。
    request: Option<Request>,
    incoming: Incoming,
    /// 送った行。古い順。
    history: Vec<String>,
    /// 履歴の中の位置と、たどる前に打っていた文字。
    recalled: Option<(usize, String)>,
    /// 止める合図を送ってから、まだ何も言ってこない。
    is_interrupted: bool,
}

impl Shell {
    pub fn is_of(&self, buffer: BufferId) -> bool {
        self.buffer == buffer
    }
}

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("shell", "Open a shell, or go back to it", LAYOUT, |c| {
        c.editor.open_shell();
        Ok(())
    }),
    CommandSpec::new("shell-send-input", "Send this line to the shell", KEY_ONLY, send).requires(in_shell),
    CommandSpec::new("shell-bol", "Move to the start of the input", KEY_ONLY, |c| {
        let doc = c.doc();
        let (at, start) = (doc.cursor(), doc.buffer.protected_end());
        let text = doc.text();
        if text.line_of(at) == text.line_of(start) && at != start {
            c.doc().set_cursor(start);
            return Ok(());
        }
        let home = c.editor.catalog.get("beginning-of-line").ok_or("No such command")?;
        (home.run)(c)
    })
    .requires(in_shell),
    CommandSpec::new("shell-previous-input", "Bring back the line sent before", KEY_ONLY, |c| recall(c, -1))
        .requires(in_shell),
    CommandSpec::new("shell-next-input", "Bring back the line sent after", KEY_ONLY, |c| recall(c, 1))
        .requires(in_shell),
    CommandSpec::new(INTERRUPT, "Interrupt what the shell is running", KEY_ONLY, interrupt)
        .requires(in_shell),
];

fn in_shell(e: &Editor) -> CommandResult {
    let is_here = e.features.shell.as_ref().is_some_and(|shell| shell.is_of(e.view().buffer));
    if is_here && e.buffer().layer == Some(LAYER) { Ok(()) } else { Err("Not in a shell buffer".into()) }
}

/// `in_shell` で確かめた後の、今いるシェル。
fn here(e: &mut Editor) -> Result<&mut Shell, String> {
    e.features.shell.as_mut().ok_or(NOT_RUNNING.into())
}

fn send(c: &mut Context<'_>) -> CommandResult {
    let request = here(c.editor)?.request.ok_or(NOT_RUNNING)?;
    let mut doc = c.doc();
    let (start, end) = (doc.buffer.protected_end(), doc.len());
    let line = doc.text().slice(start..end).into_owned();
    // 送った行は、出力の一部になる
    doc.buffer.write_protected(end..end, "\n");
    let end = doc.len();
    doc.set_cursor(end);
    let shell = here(c.editor)?;
    shell.incoming.start_line();
    (shell.recalled, shell.is_interrupted) = (None, false);
    if !line.trim().is_empty() && shell.history.last() != Some(&line) {
        shell.history.push(line.clone());
        if shell.history.len() > HISTORY_MAX {
            shell.history.remove(0);
        }
    }
    c.editor.effects.push(Effect::Tell(request, Order::Line(line)));
    Ok(())
}

fn recall(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let doc = c.doc();
    let input = doc.buffer.protected_end()..doc.len();
    let typed = doc.text().slice(input.clone()).into_owned();
    let shell = here(c.editor)?;
    let last = shell.history.len();
    let (at, draft) = shell.recalled.take().unwrap_or((last, typed));
    let to = at.checked_add_signed(direction as isize).filter(|to| *to <= last);
    let line = match to {
        None => {
            shell.recalled = (at < last).then_some((at, draft));
            return Err(if direction < 0 { "No earlier line" } else { "No later line" }.into());
        }
        Some(to) if to == last => draft,
        Some(to) => {
            shell.recalled = Some((to, draft));
            shell.history[to].clone()
        }
    };
    let end = input.start + line.len();
    c.doc().replace_to(input, &line, EditKind::Paste, end);
    Ok(())
}

/// 前の合図から何も言ってこなければ、聞かないものとして、起動し直す。
fn interrupt(c: &mut Context<'_>) -> CommandResult {
    let shell = here(c.editor)?;
    let request = shell.request.ok_or(NOT_RUNNING)?;
    if shell.is_interrupted {
        c.editor.cancel(request);
        c.editor.restart_shell();
    } else {
        shell.is_interrupted = true;
        c.editor.effects.push(Effect::Tell(request, Order::Interrupt));
        c.echo("Interrupted (C-c C-c again restarts the shell)");
    }
    Ok(())
}

impl Editor {
    /// 開いていれば、そこへ戻る。終わっていれば、動かし直す。
    fn open_shell(&mut self) {
        let is_kept = |shell: &Shell| self.buffers.get(shell.buffer).is_some_and(|b| b.layer == Some(LAYER));
        let open = self.features.shell.as_ref().filter(|shell| is_kept(shell));
        let (id, is_running) = match open {
            Some(shell) => (shell.buffer, shell.request.is_some()),
            None => {
                let name = self.buffers.unique_name(NAME, None);
                let ending = self.env.line_ending;
                let buffer = Buffer::note(name, LAYER, ACTIONS, self.base_dir(), ending).with_output();
                let id = self.buffers.add(buffer);
                self.features.shell = Some(Shell {
                    buffer: id,
                    request: None,
                    incoming: Incoming::default(),
                    history: Vec::new(),
                    recalled: None,
                    is_interrupted: false,
                });
                (id, false)
            }
        };
        self.visit(id, Pane::Here, None);
        if !is_running {
            self.start_shell(id);
        }
    }

    fn start_shell(&mut self, id: BufferId) {
        let dir = self.buffers[id].folder.clone().unwrap_or_else(|| self.base_dir());
        let request = self.start(Task::Shell { dir }, Some(id), |e, answer, _| e.shell_answered(answer));
        if let Some(shell) = &mut self.features.shell {
            (shell.request, shell.is_interrupted) = (Some(request), false);
        }
    }

    fn restart_shell(&mut self) {
        let Some(id) = self.features.shell.as_ref().map(|shell| shell.buffer) else { return };
        self.shell_noted("\n^C\n");
        self.start_shell(id);
        self.echo("Restarted the shell");
    }

    fn shell_answered(&mut self, answer: Answer) {
        let Some(shell) = self.features.shell.as_mut().filter(|s| s.request == Some(answer.request)) else {
            return;
        };
        let was_interrupted = shell.is_interrupted;
        match answer.reply {
            Reply::Said(text) => {
                shell.is_interrupted = false;
                self.shell_said(&text);
            }
            // 合図を送れず、代わりに終わらせた
            Reply::Ended(Ok(())) if was_interrupted => self.restart_shell(),
            Reply::Ended(how) => {
                shell.request = None;
                self.shell_noted("\nProcess finished\n");
                if let Err(reason) = how {
                    self.echo(reason);
                }
            }
            _ => {}
        }
    }

    /// こちらの知らせを書く。前のシェルが指示の途中で終わっていても、続きとは読まない。
    fn shell_noted(&mut self, text: &str) {
        let Some(shell) = &mut self.features.shell else { return };
        shell.incoming = Incoming::default();
        self.shell_said(text);
    }

    /// 出力を、打ちかけの行の前に書く。その行にいたカーソルは、行と一緒に動く。
    fn shell_said(&mut self, text: &str) {
        let Some(shell) = &mut self.features.shell else { return };
        let Added { back, text } = shell.incoming.take(text);
        let id = shell.buffer;
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        let start = buffer.protected_end();
        // 読み返している所は、動かさない
        for window in self.windows.ids() {
            if self.windows.view(window).is_some_and(|v| v.buffer == id && v.cursor() >= start) {
                self.display.reveals.push(window);
            }
        }
        buffer.write_protected(start - back..start, &text);
        // 終わらない出力が、メモリを使い切らないようにする
        let end = buffer.protected_end();
        if end > KEEP_BYTES * 2 {
            let text = buffer.text();
            let old = text.line_range(text.line_of(end - KEEP_BYTES)).start;
            buffer.write_as_owner(&[(0..old, "")]);
        }
    }
}
