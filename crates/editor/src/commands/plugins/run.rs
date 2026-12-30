//! プラグインのコマンドを動かし、返ってきた変え方を本文に加える。
//!
//! 待つ間も編集でき、`C-g` でやめられる。マクロの中では、次の 1 打が前の本文に入らないよう、終わるまで待つ。

use std::time::Duration;

use constants::plugin::{MAX_INPUT_BYTES, NOTICE};
use plugin::{Change, Input, Order};

use crate::command::{CommandResult, Context};
use crate::editor::Editor;
use crate::event::{Reply, Request, Task};
use crate::extension::Edits;
use crate::model::buffer::BufferId;
use crate::model::doc::Doc;
use crate::outside::jobs::Answer;
use crate::window::layout::WindowId;

/// 動いているもの。
#[derive(Debug)]
pub(super) struct Run {
    request: Request,
    command: &'static str,
    window: WindowId,
    pub buffer: BufferId,
    /// 頼んだときの、本文の版とカーソル。どちらも変わっていなければ、カーソルを動かしてよい。
    seq: u64,
    cursor: usize,
    /// 長く掛かっていると知らせるのを待っている。
    notice: Request,
}

pub(super) fn run(c: &mut Context<'_>) -> CommandResult {
    let command = c.command;
    let program = c.editor.features.plugins.added.get(command).ok_or("The plugin is gone")?.clone();
    let window = c.editor.windows.focus();
    let doc = c.doc();
    let (buffer, seq, cursor) = (doc.view.buffer, doc.buffer.log().seq(), doc.cursor());
    if doc.len() > MAX_INPUT_BYTES {
        return Err(format!("A plugin takes up to {} MB of text", MAX_INPUT_BYTES >> 20));
    }
    let name = doc.buffer.path.as_ref().and_then(|p| p.file_name());
    let input = Input {
        command: command.to_owned(),
        text: doc.text().clone(),
        cursor,
        selection: doc.selection().filter(|s| !s.is_empty()),
        file_name: name.map(|name| name.to_string_lossy().into_owned()),
        language: doc.buffer.language.name.to_owned(),
    };
    let e = &mut *c.editor;
    let limit = Duration::from_secs(e.configured().plugin_timeout as u64);
    let task = Task::Plugin(Order::Run { program, input: Box::new(input), limit });
    let request = e.start_awaited(task, |e, answer, _| e.plugin_ran(answer), Editor::forget_run);
    e.belongs_to(request, buffer);
    let notice = e.wait(NOTICE, |e, answer, _| {
        let run = e.features.plugins.runs.iter().find(|run| run.notice == answer.request);
        if let Some(shown) = run.map(Run::label) {
            e.echo(shown);
        }
    });
    e.features.plugins.runs.push(Run { request, command, window, buffer, seq, cursor, notice });
    Ok(())
}

impl Run {
    fn label(&self) -> String {
        format!("Running {}… (C-g to cancel)", self.command)
    }
}

impl Editor {
    pub(crate) fn is_running_plugin(&self) -> bool {
        !self.features.plugins.runs.is_empty()
    }

    /// マクロが、プラグインの終わるのを待っている。
    pub(crate) fn is_macro_waiting(&self) -> bool {
        self.keyboard.is_running_macro() && self.is_running_plugin()
    }

    /// 動いているものをすべてやめる。
    pub(crate) fn quit_plugins(&mut self) {
        while let Some(run) = self.features.plugins.runs.first() {
            let request = run.request;
            self.cancel(request);
            self.take_plugin_run(request);
        }
    }

    fn forget_run(&mut self, request: Request) {
        self.take_plugin_run(request);
    }

    fn take_plugin_run(&mut self, request: Request) -> Option<Run> {
        let runs = &mut self.features.plugins.runs;
        let run = runs.remove(runs.iter().position(|run| run.request == request)?);
        self.cancel(run.notice);
        if self.message() == Some(&run.label()) {
            self.notes.echo = None;
        }
        Some(run)
    }

    fn plugin_ran(&mut self, answer: Answer) {
        let Some(run) = self.take_plugin_run(answer.request) else { return };
        let ran = match answer.reply {
            Reply::Plugin(plugin::Answer::Ran(ran)) => ran,
            Reply::Ended(Err(reason)) => Err(reason),
            _ => return,
        };
        match ran.and_then(|change| self.apply_change(&run, change)) {
            Ok(Some(message)) => self.echo(format!("[{}] {message}", run.command)),
            Ok(None) => {}
            Err(reason) => self.fail(format!("[{}] {reason}", run.command)),
        }
    }

    /// 1 回の undo で戻るように加える。カーソルは、使う人が待っていたときだけ動かす。
    fn apply_change(&mut self, run: &Run, change: Change) -> Result<Option<String>, String> {
        let buffer = self.buffers.get(run.buffer).ok_or("The buffer is gone")?;
        let view = self.windows.view(run.window).filter(|view| view.buffer == run.buffer);
        let is_waiting = buffer.log().seq() == run.seq && view.is_some_and(|view| view.cursor == run.cursor);
        if !change.edits.is_empty() {
            let edits = Edits { request: run.request, buffer: run.buffer, seq: run.seq, edits: change.edits };
            self.apply_edits(edits)?;
        }
        if let Some(cursor) = change.cursor.filter(|_| is_waiting)
            && let (Some(buffer), Some(view)) =
                (self.buffers.get_mut(run.buffer), self.windows.view_mut(run.window))
        {
            let mut doc = Doc { buffer, view };
            doc.set_cursor(cursor);
            doc.clear_mark();
            if let Some(mark) = change.mark {
                doc.set_mark(mark);
            }
            self.display.reveals.push(run.window);
        }
        Ok(change.message)
    }
}
