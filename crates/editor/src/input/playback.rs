//! 編集の履歴の再生。
//!
//! 本文の写しを進め、描くときだけ、ペインの本文の代わりに見せる (`seen`)。ペインが見ているバッファは変わらないので、
//! 途中の本文が保存されることも、ほかの機能が写しを見ることも無い。

use std::time::Duration;

use crate::commands::QUIT_KEY;
use crate::display::{self, Rows};
use crate::editor::Editor;
use crate::event::{Input, Request};
use crate::input::mode::Mode;
use crate::model::buffer::{Buffer, BufferId};
use crate::model::doc::Doc;
use crate::model::view::View;
use crate::outside::host::{Host, TextMeasure};
use crate::window::layout::WindowId;

#[derive(Debug)]
pub(crate) struct Playback {
    window: WindowId,
    source: BufferId,
    /// 写しと、それを見る位置。
    view: View,
    total: usize,
    shown: usize,
    every: Duration,
    next: Request,
    pub hint: String,
}

impl Playback {
    fn tell(&mut self) {
        let (shown, total, every) = (self.shown, self.total, self.every.as_millis());
        self.hint = format!("Playback {shown}/{total}, {every} ms (any key stops it)");
    }
}

impl Editor {
    /// 本文のペインで、覚えている最初の本文から今の本文まで、`every` ごとに 1 回分ずつ見せる。見せる編集が無ければ `false`。
    pub(crate) fn start_playback(&mut self, every: Duration) -> bool {
        let (window, source) = (self.windows.target(), self.windows.target_view().buffer);
        let total = self.buffers[source].undo_steps();
        if total == 0 {
            return false;
        }
        let copy = self.buffers.add_hidden(Buffer::replica(&self.buffers[source]));
        let mut view = self.windows.target_view().onto(copy, &self.buffers[copy]);
        if let Some(buffer) = self.buffers.get_mut(copy) {
            let mut doc = Doc { buffer, view: &mut view };
            while doc.undo() {}
        }
        let next = self.wait_for_playback(every);
        let mut playback =
            Playback { window, source, view, total, shown: 0, every, next, hint: String::new() };
        playback.tell();
        // 前のコマンドの知らせを、再生している間の知らせと取り違えない
        self.notes.echo = None;
        self.mode = Mode::Playback(Box::new(playback));
        self.display.reveals.push(window);
        true
    }

    fn wait_for_playback(&mut self, every: Duration) -> Request {
        self.wait(every, |e, _, host| e.play_on(host))
    }

    fn play_on(&mut self, host: &mut dyn Host) {
        let Mode::Playback(playback) = &self.mode else { return };
        let (window, every) = (playback.window, playback.every);
        // 写しには、始めたときより先の、やり直せる分も残っている
        if playback.shown == playback.total {
            return self.end_playback("Playback finished");
        }
        // 送って離れた所を見ているなら、引き戻さない
        if self.with_seen(window, host, |r, view| display::is_cursor_visible(r, view)) == Some(true) {
            self.display.reveals.push(window);
        }
        let next = self.wait_for_playback(every);
        let Mode::Playback(playback) = &mut self.mode else { return };
        if let Some(buffer) = self.buffers.get_mut(playback.view.buffer) {
            Doc { buffer, view: &mut playback.view }.redo();
        }
        playback.next = next;
        playback.shown += 1;
        playback.tell();
    }

    /// ほかのものが同じペインに出ていれば、そこで終える。次の 1 打を、もう見えない再生を止めるのに使わない。
    pub(crate) fn keep_playback(&mut self) {
        if let Mode::Playback(playback) = &self.mode
            && self.playing_in(playback.window).is_none()
        {
            self.stop_playback();
        }
    }

    /// 再生していれば、途中で終える。見ていた所も選択も、始める前のまま。
    pub(crate) fn stop_playback(&mut self) {
        self.end_playback("Playback stopped");
    }

    fn end_playback(&mut self, message: &str) {
        let Some(playback) = self.mode.take_playback() else { return };
        self.cancel(playback.next);
        self.buffers.remove(playback.view.buffer);
        // 間に届いた知らせ (保存できなかったことなど) は残す
        self.notes.echo.get_or_insert_with(|| message.to_owned());
    }

    /// そのペインで見せている再生。裏で開いたファイルが同じペインに出れば、そちらを見せる。
    fn playing_in(&self, window: WindowId) -> Option<&Playback> {
        let Mode::Playback(playback) = &self.mode else { return None };
        let is_there = self.windows.view(window).is_some_and(|view| view.buffer == playback.source);
        (playback.window == window && is_there).then_some(playback)
    }

    /// ペインに描くもの。再生している間だけ、ペインが見ているものと違う。
    pub(crate) fn seen(&self, window: WindowId) -> Option<&View> {
        self.playing_in(window).map(|playback| &playback.view).or_else(|| self.windows.view(window))
    }

    /// 描いているとおりの段の並びとして使う。コマンドが本文を読み書きするには `with_rows`。
    pub(super) fn with_seen<R>(
        &mut self,
        window: WindowId,
        measure: &dyn TextMeasure,
        body: impl FnOnce(&Rows<'_>, &mut View) -> R,
    ) -> Option<R> {
        if self.playing_in(window).is_none() {
            return self.with_rows(window, measure, body);
        }
        let layout = self.layout_seen(window, measure)?;
        let Mode::Playback(playback) = &mut self.mode else { return None };
        let text = self.buffers[playback.view.buffer].text();
        Some(body(&Rows::new(text, layout), &mut playback.view))
    }

    /// 使う人が何かすれば、再生を終える。終えるためだけに使ったなら `true`。
    ///
    /// 修飾キーの付いたキーはコマンドなので、終えてから働かせる。
    pub(super) fn interrupts_playback(&mut self, input: &Input) -> bool {
        if !matches!(self.mode, Mode::Playback(_)) {
            return false;
        }
        let is_command = match input {
            Input::Key(chord) => *chord != QUIT_KEY && (chord.ctrl || chord.alt || chord.command),
            Input::Preedit(preedit) if preedit.text.is_empty() => return false,
            // 落としたものを捨てない
            Input::Drop { paths, .. } => !paths.is_empty(),
            Input::Text(_)
            | Input::Preedit(_)
            | Input::Drag { .. }
            | Input::Click { .. }
            | Input::ClickField { .. }
            | Input::Press { .. }
            | Input::Candidate(_)
            | Input::MoveTab { .. } => false,
            // 見ながら、送ったり境目を引いたりできる
            Input::Release
            | Input::DragBorder { .. }
            | Input::ResetBorder { .. }
            | Input::Host(_)
            | Input::Resize { .. }
            | Input::Scroll { .. }
            | Input::ScrollTo { .. } => return false,
        };
        self.stop_playback();
        !is_command
    }
}
