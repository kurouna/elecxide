//! 裏で作る答えを待つことと、届いた答えの行き先。待つ間も編集でき、答えは頼んだ所か、隣のペインに出す。

use std::ops::Range;

use constants::shell::TICK;

use crate::command::CommandResult;
use crate::commands::{PROTECTED, READ_ONLY};
use crate::editor::Editor;
use crate::event::Request;
use crate::input::keymap::Layer;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::doc::Doc;
use crate::model::language::Language;
use crate::model::marker::Span;
use crate::model::view::View;
use crate::outside::files::Pane;

pub(in crate::commands) const LAYER: Layer = Layer("output");

/// 答えと入れ替える所。待つ間の編集に付いて動く。
#[derive(Debug)]
pub(in crate::commands) struct Place {
    buffer: BufferId,
    span: Span,
    /// 頼んだときの文字。変わっていれば、入れ替えない。
    pub before: String,
    /// バッファの全体。前や後ろに足されただけでも、変わったとみなす。
    is_whole: bool,
}

/// 待っているもの。
#[derive(Debug)]
struct Wait {
    request: Request,
    label: String,
    /// 秒数の前に添えること。
    detail: String,
    waited: u64,
    /// たいていは一瞬で終わる。長く掛かるまで出さない。
    is_quick: bool,
}

/// 待っているものと、それを伝える文。
#[derive(Debug, Default)]
pub(crate) struct Waits {
    all: Vec<Wait>,
    /// 経った秒数を出し直すのを待っている。
    tick: Option<Request>,
    /// 最後に出した文。ほかの知らせを消さない。
    shown: String,
}

impl Editor {
    // --- 待つ ---

    /// `request` を待っていることと、経った秒数を、終わるまで伝える。
    pub(in crate::commands) fn begin_waiting(&mut self, request: Request, label: String) {
        self.add_wait(Wait { request, label, detail: String::new(), waited: 0, is_quick: false });
        self.show_waiting();
    }

    /// `begin_waiting` と同じ。ただし、一瞬で終わるなら何も出さない。
    pub(in crate::commands) fn begin_quick_waiting(&mut self, request: Request, label: String) {
        self.add_wait(Wait { request, label, detail: String::new(), waited: 0, is_quick: true });
    }

    fn add_wait(&mut self, wait: Wait) {
        self.features.waits.all.push(wait);
        self.tick();
    }

    /// 伝えることを替える。
    pub(in crate::commands) fn update_waiting(&mut self, request: Request, label: &str, detail: String) {
        let Some(wait) = self.features.waits.all.iter_mut().find(|w| w.request == request) else { return };
        (wait.label, wait.detail) = (label.to_owned(), detail);
        self.keep_waiting_shown();
    }

    /// もう待たない。待つものが無くなれば、秒数を出し直すのもやめ、出していた文も消す。
    pub(in crate::commands) fn end_waiting(&mut self, request: Request) {
        let waits = &mut self.features.waits;
        waits.all.retain(|w| w.request != request);
        if let Some(tick) = waits.tick.take_if(|_| waits.all.is_empty()) {
            self.cancel(tick);
            self.notes.echo.take_if(|echo| *echo == self.features.waits.shown);
        }
    }

    fn show_waiting(&mut self) {
        let is_shown = |wait: &&Wait| !wait.is_quick || wait.waited > 0;
        let Some(wait) = self.features.waits.all.iter().rfind(is_shown) else { return };
        let seconds = if wait.waited > 0 { format!("{}s", wait.waited) } else { String::new() };
        let mut shown = format!("{}…", wait.label);
        for (told, before) in
            [(&wait.detail, " "), (&seconds, if wait.detail.is_empty() { " " } else { ", " })]
        {
            if !told.is_empty() {
                shown += before;
                shown += told;
            }
        }
        shown += " (C-g to cancel)";
        self.echo(shown.clone());
        self.features.waits.shown = shown;
    }

    /// 待つ間に使う人が見ているものは、消さない。
    fn keep_waiting_shown(&mut self) {
        if self.message().is_none_or(|message| message == self.features.waits.shown) {
            self.show_waiting();
        }
    }

    fn tick(&mut self) {
        if self.features.waits.tick.is_some() || self.features.waits.all.is_empty() {
            return;
        }
        let tick = self.wait(TICK, |e, _, _| {
            e.features.waits.tick = None;
            e.features.waits.all.iter_mut().for_each(|wait| wait.waited += 1);
            e.keep_waiting_shown();
            e.tick();
        });
        self.features.waits.tick = Some(tick);
    }

    // --- 答え ---

    /// 今のバッファの `range` を、答えと入れ替える所にする。
    pub(in crate::commands) fn place(&mut self, range: Range<usize>, is_whole: bool) -> Option<Place> {
        let id = self.view().buffer;
        let buffer = self.buffers.get_mut(id)?;
        let before = buffer.text().slice(range.clone()).into_owned();
        Some(Place { buffer: id, before, span: buffer.span(range), is_whole })
    }

    /// 頼んだ所の文字が変わっていなければ、答えと入れ替える。1 回の undo で戻る。
    pub(in crate::commands) fn fill_in(&mut self, place: &Place, text: &str) -> CommandResult {
        let is_shown = self.windows.target_view().buffer == place.buffer;
        let window = self.windows.target();
        let buffer = self.buffers.get_mut(place.buffer).ok_or("The buffer is gone")?;
        let range = place.span.range();
        if buffer.read_only {
            return Err(READ_ONLY.into());
        }
        let has_grown = place.is_whole && range != (0..buffer.text().len());
        if has_grown || buffer.text().slice(range.clone()) != place.before {
            return Err("The text has changed meanwhile".into());
        }
        let mut other = View::new(place.buffer, buffer);
        let view = self.windows.view_mut(window).filter(|_| is_shown).unwrap_or(&mut other);
        view.catch_up(buffer);
        let mut doc = Doc { buffer, view };
        // ほかの所を書いているなら、そこに居てもらう
        let was_here = (range.start..=range.end).contains(&doc.cursor());
        let cursor = doc.cursor();
        doc.break_undo();
        let inserted = doc.replace_span(range, text, cursor);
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

    /// 答えを見せているバッファ。
    pub(in crate::commands) fn output(&self, name: &str) -> Option<BufferId> {
        self.buffers.find(|b: &Buffer| b.kind == BufferKind::Listing && b.name == name)
    }

    /// 答えを、隣のペインの `name` に見せる。前の答えは消す。
    pub(in crate::commands) fn show_output(&mut self, name: &str, language: &str, text: String) -> BufferId {
        let new = Buffer::listing(name, self.env.line_ending).with_output();
        let id = self.output(name).unwrap_or_else(|| self.buffers.add(new));
        if let Some(buffer) = self.buffers.get_mut(id) {
            let encoding = buffer.encoding.clone();
            buffer.reset(text, encoding);
            buffer.set_language(Language::of_name(language));
            (buffer.layer, buffer.truncate_lines, buffer.last_point) = (Some(LAYER), None, 0);
            self.windows.restart(id, &self.buffers[id]);
            self.visit(id, Pane::Beside { stay: true }, None);
        }
        id
    }
}
