//! 入力の流れ。受けた入力を振り分け、待っている仕事を順に行い、後始末をする。

use std::collections::BTreeMap;

use constants::editing::MAX_REPEAT_BYTES;

use crate::command::Prefix;
use crate::display::place::Place;
use crate::display::{self, Rows, Screen};
use crate::editor::{Editor, Viewport};
use crate::event::{Handled, Input, Outcome, Sizes};
use crate::model::buffer::{Buffer, BufferId};
use crate::model::refusal;
use crate::model::view::View;
use crate::outside::files::OpenPlan;
use crate::outside::host::{Host, TextMeasure};
use crate::window::layout::WindowId;

/// 順に行う仕事。ファイルを開いている間や、マクロの中のプラグインが終わるまでは、ここで待つ。
#[derive(Debug)]
pub(crate) enum Step {
    /// マクロの 1 打。
    Input(Input),
    Open(OpenPlan),
    /// 名前のコマンド。足りないことは尋ねる。
    Run(&'static str, Vec<String>),
    /// 残りの回数だけマクロを打つ。本文の合計が `limit` を超えたらやめる。
    Macro {
        times: i64,
        limit: usize,
    },
    /// マクロの終わり。バッファごとに、始めた後の編集を 1 回の undo にまとめる。
    MacroEnd(MacroStart),
}

/// マクロを始めたときの、バッファごとの次の群の番号。途中で出来たバッファは無い。
#[derive(Debug)]
pub(crate) struct MacroStart(BTreeMap<BufferId, u64>);

impl Editor {
    /// 入力を 1 つ処理する。印字できるキーに割り当てが無ければ `Handled::No` を返すので、
    /// 呼び出し側は続けて `Input::Text` を渡す。
    ///
    /// ファイルを開いている間など (`is_waiting`) は、打鍵を渡さない。前のファイルに入ってしまうので、呼び出し側が待たせる。
    pub fn handle(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        let mut handled = Handled::Yes;
        match input {
            Input::Host(event) => self.host_event(event, host),
            Input::Resize { width, height, line_height, sizes } => {
                let sizes = Sizes {
                    tabs: sizes.tabs.max(0.),
                    mode_line: sizes.mode_line.max(0.),
                    bottom: sizes.bottom.max(0.),
                    bottom_margin: sizes.bottom_margin.max(0.),
                    text_margin: sizes.text_margin.max(0.),
                    text_edge: sizes.text_edge.max(0.),
                    list_line: sizes.list_line.max(1.),
                    list_margin: sizes.list_margin.max(0.),
                };
                self.display.viewport = Viewport { width, height, line_height: line_height.max(1.), sizes };
                // 書体だけが替わって、広さも行の高さも同じことがある
                self.display.seen.values_mut().for_each(|shape| *shape = None);
            }
            Input::Scroll { window, rows: n } => {
                _ = self.with_seen(window, host, |rows, view| {
                    view.top = display::clamp(rows, rows.step(&view.top, n));
                })
            }
            Input::ScrollTo { window, progress } => {
                self.with_seen(window, host, |rows, view| display::set_progress(rows, view, progress));
            }
            input => handled = self.typed(input, host),
        }
        self.drain(host);
        self.settle(host);
        handled
    }

    /// 使う人の代わりに、名前でコマンドを実行する。足りない引数があれば、ミニバッファで尋ねる。外からは `call` を使う。
    pub fn execute(
        &mut self,
        name: &str,
        prefix: Option<Prefix>,
        args: Vec<String>,
        host: &mut dyn Host,
    ) -> Outcome {
        (self.notes.echo, self.notes.failure) = (None, None);
        match self.catalog.get(name) {
            Some(spec) => match self.checked(spec, prefix, args) {
                Ok(args) => self.run(spec, prefix, args, host),
                Err(reason) => self.fail(reason),
            },
            None => self.fail(format!("Unknown command: {name}")),
        }
        self.drain(host);
        self.settle(host);
        if let Some(reason) = self.notes.failure.take() {
            return Outcome::Failed(reason);
        }
        match self.mode.prompt() {
            Some(mb) => Outcome::Asking(mb.label.clone()),
            None if self.is_opening() || self.is_awaited() => Outcome::Working,
            None => Outcome::Done(self.notes.echo.clone()),
        }
    }

    /// カーソルと選択を置く。`mark` があれば、そこからカーソルまでを選ぶ。
    pub fn select(&mut self, mark: Option<usize>, cursor: usize, host: &mut dyn Host) {
        let mut doc = self.doc();
        doc.clear_mark();
        if let Some(mark) = mark {
            doc.set_mark(mark);
        }
        doc.set_cursor(cursor);
        self.display.reveal = true;
        self.settle(host);
    }

    fn is_command_next(&self) -> bool {
        matches!(self.keyboard.steps.front(), Some(Step::Run(..)))
    }

    /// 次のコマンドが、ワークスペースを書き終わるのを待っている。書いている間は、替えることを断られる。
    pub(crate) fn is_command_held(&self) -> bool {
        self.is_command_next() && self.is_saving_workspace()
    }

    fn drain(&mut self, host: &mut dyn Host) {
        loop {
            // 打ったときは、1 打ごとに候補を作り直している。再生でも、同じ候補から選ぶ
            if self.keyboard.is_running_macro() {
                self.refresh_minibuffer();
            }
            if self.is_waiting() {
                break;
            }
            // 尋ねている間に次のコマンドを始めると、問いが消える
            if self.mode.prompt().is_some() && self.is_command_next() {
                break;
            }
            let Some(step) = self.keyboard.steps.pop_front() else { break };
            match step {
                Step::Input(input) => self.replay(input, host),
                Step::Open(plan) => self.start_opening(plan),
                Step::Run(name, args) => self.run_named(name, args, host),
                Step::Macro { times, limit } => self.replay_macro(times, limit),
                Step::MacroEnd(start) => self.end_macro(&start),
            }
            // 溜めずに追い付く。続けて多く編集しても、離れたペインが位置を失わない
            self.follow_edits();
        }
    }

    pub(crate) fn macro_start(&mut self) -> MacroStart {
        MacroStart(self.buffers.iter_mut().map(|(id, buffer)| (id, buffer.history.next_id())).collect())
    }

    fn end_macro(&mut self, start: &MacroStart) {
        for (id, buffer) in self.buffers.iter_mut() {
            buffer.history.merge_since(start.0.get(&id).copied().unwrap_or(0));
        }
    }

    /// 待っている仕事をやめる。マクロの途中なら、そこまでの編集をまとめて終える。
    pub(crate) fn drop_steps(&mut self) {
        for step in std::mem::take(&mut self.keyboard.steps) {
            if let Step::MacroEnd(start) = step {
                self.end_macro(&start);
            }
        }
    }

    /// 1 回分を積む。残りは打ち終えてから積むので、回数が多くても溜まらない。
    fn replay_macro(&mut self, times: i64, limit: usize) {
        if times < 1 {
            return;
        }
        if self.buffers.total_bytes() > limit {
            return self.echo(format!("Macro stopped: it added over {MAX_REPEAT_BYTES} bytes"));
        }
        self.keyboard.steps.push_front(Step::Macro { times: times - 1, limit });
        for input in self.keyboard.macros.last().iter().rev() {
            self.keyboard.steps.push_front(Step::Input(input.clone()));
        }
    }

    /// 使う人の入力。マクロの再生と違って、記録する。
    fn typed(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        self.keyboard.typed += 1;
        // 再生を止めるだけの入力は、記録しない。打ち直すときには、もう再生していないこともある
        if self.interrupts_playback(&input) {
            return Handled::Yes;
        }
        self.keyboard.macros.record(input.clone());
        let key = if let Input::Key(chord) = &input { chord.printable() } else { None };
        let handled = self.step(input, host);
        if handled == Handled::No
            && let Some(c) = key
        {
            self.keyboard.macros.expect_text(c);
        }
        handled
    }

    /// マクロの 1 打。使われなかったキーを文字にするのは、打つときは UI の役目。
    fn replay(&mut self, input: Input, host: &mut dyn Host) {
        self.stop_playback();
        let key = if let Input::Key(chord) = &input { chord.printable() } else { None };
        if self.step(input, host) == Handled::No
            && let Some(c) = key
        {
            _ = self.step(Input::Text(c.into()), host);
        }
    }

    /// キーを打つか、カーソルか本文が変われば、カーソルを見える所に出す。境目を引いたりしただけなら、読んでいる所を動かさない。
    fn step(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        let before = self.whereabouts();
        self.display.reveal |= matches!(input, Input::Key(_) | Input::Text(_));
        let is_pointing = matches!(input, Input::Click { .. } | Input::Drag { .. });
        let handled = self.take(input, host);
        self.tell_refusals();
        // 押している所の文字を動かすと、震えただけで離れた文字まで選ぶ
        let is_held = is_pointing && self.keyboard.grab.is_some();
        self.display.reveal |= !is_held && self.whereabouts() != before;
        handled
    }

    /// コマンドを通らない編集も、断ったらその場で知らせる。残すと、次のコマンドのせいになる。
    fn tell_refusals(&mut self) {
        let is_refused =
            |refused: bool, (_, buffer): (BufferId, &mut Buffer)| buffer.take_refusal() | refused;
        if self.buffers.iter_mut().fold(false, is_refused) {
            self.fail(refusal::PROTECTED.into());
        }
    }

    fn whereabouts(&self) -> (WindowId, BufferId, usize, u64, bool) {
        let (view, buffer) = (self.view(), self.buffer());
        let is_composing = !self.keyboard.preedit.text.is_empty();
        (self.windows.focus(), view.buffer, view.cursor, buffer.log().seq(), is_composing)
    }

    fn take(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        match input {
            Input::Key(chord) => {
                self.keyboard.grab = None;
                return self.key(chord, host);
            }
            Input::Text(s) => {
                self.keyboard.grab = None;
                self.text(&s, host);
            }
            Input::Preedit(preedit) => self.show_preedit(preedit.checked()),
            Input::Drag { window, x, y } => self.drag(window, (x, y), host),
            Input::Release => self.display.reveal |= self.keyboard.grab.take().is_some(),
            Input::Click { window, x, y, extend, clicks } => self.click(window, (x, y), extend, clicks, host),
            Input::ClickField { x } => self.click_field(x, host),
            Input::Press { window, action } => self.press(window, action, host),
            Input::Candidate(pick) => self.pick(pick, host),
            Input::Drop { window, paths } => self.dropped(window, paths),
            Input::MoveTab { buffer, to } => self.buffers.move_tab(buffer, to),
            Input::DragBorder { border, at, is_done } => self.move_border(&border, Some(at), is_done),
            Input::ResetBorder { border } => self.move_border(&border, None, true),
            // 残りは `handle` が受ける
            Input::Host(_) | Input::Resize { .. } | Input::Scroll { .. } | Input::ScrollTo { .. } => {}
        }
        Handled::Yes
    }

    /// 入力の後始末。見えているビューを今の本文に合わせ、カーソルを見える所に置く。
    pub(crate) fn settle(&mut self, host: &mut dyn Host) {
        // 裏からの返事や外からの頼みは、`step` を通らない
        self.tell_refusals();
        self.release_waiting();
        self.drop_unneeded_waits();
        self.ask_about_conflicts(host);
        self.follow_edits();
        self.keep_playback();
        self.part_undo();
        // ペインを移っただけのときも、使ったことになる
        self.buffers.touch(self.windows.target_view().buffer);
        // マクロの途中で捨てると、終わってから 1 回にまとめられない
        if !self.keyboard.is_running_macro() {
            self.buffers.trim_undo(self.settings().max_undo);
        }
        // 候補を試しに見せると、見えているものが変わる。見えているものに合わせるのは、その後
        self.refresh_minibuffer();
        self.read_shown();
        self.keep_diff();
        self.keep_previews();
        self.keep_agent();
        self.keep_plugins();
        self.look_around();
        self.keep_watch();
        self.keep_auto_save();
        self.keep_clock(host);
        self.refresh_panels();
        self.keep_seen(host);
        if std::mem::take(&mut self.display.reveal) {
            self.reveal_cursor(self.windows.focus(), host);
        }
        let unplaced = self.windows.take_unplaced();
        for window in std::mem::take(&mut self.display.reveals).into_iter().chain(unplaced) {
            self.reveal_cursor(window, host);
        }
        if let Some((window, lines)) = self.display.shown_lines.take() {
            self.with_rows(window, host, |rows, view| display::reveal_lines(rows, view, lines));
        }
        self.keep_field(host);
        self.align_sides(host);
        self.align_previews(host);
        self.note_seen(host);
        self.quit_when_ready();
    }

    /// 別のペインやバッファへ移ったら、移る前のバッファの入力をそこで区切る。
    fn part_undo(&mut self) {
        let now = (self.windows.focus(), self.view().buffer);
        let before = self.keyboard.place.replace(now);
        if let Some((_, buffer)) = before.filter(|before| *before != now)
            && let Some(buffer) = self.buffers.get_mut(buffer)
        {
            buffer.history.finish_group();
        }
    }

    /// 広さか段の並べ方の変わったペインは、カーソルが見えていたなら、見えるままにする。離れた所を読んでいるペインは、引き戻さない。
    fn keep_seen(&mut self, host: &dyn Host) {
        let seen = std::mem::take(&mut self.display.seen);
        let changed =
            seen.into_iter().filter(|(id, shape)| *shape != self.shape_of(*id, host)).map(|(id, _)| id);
        let changed: Vec<_> = changed.collect();
        self.display.reveals.extend(changed);
    }

    fn note_seen(&mut self, host: &mut dyn Host) {
        for id in self.windows.ids() {
            if self.with_seen(id, host, |rows, view| display::is_cursor_visible(rows, view)) == Some(true) {
                let shape = self.shape_of(id, host);
                self.display.seen.insert(id, shape);
            }
        }
    }

    /// 段の並べ方と、段の高さ。
    fn shape_of(&self, window: WindowId, measure: &dyn TextMeasure) -> Option<(Screen, f32)> {
        self.windows.view(window)?;
        Some((self.layout(Place::Window(window), measure).screen, self.display.viewport.line_height))
    }

    /// 入力欄のカーソルを、見える所に置く。
    fn keep_field(&mut self, measure: &dyn TextMeasure) {
        let Some(mb) = self.mode.prompt() else { return };
        let field = Rows::new(mb.buffer.text(), self.layout(Place::Field, measure));
        let scroll = display::field_scroll(&field, &mb.view);
        self.mode.prompt_mut().into_iter().for_each(|mb| mb.view.scroll_x = scroll);
    }

    fn reveal_cursor(&mut self, window: WindowId, host: &mut dyn Host) {
        let taken = self.tail_width(window, host);
        let covered = self.covered_rows(window);
        self.with_seen(window, host, |rows, view| display::reveal_cursor(rows, view, taken, covered));
    }

    /// ペインの本文を、段の並びとして使う。
    pub(crate) fn with_rows<R>(
        &mut self,
        window: WindowId,
        measure: &dyn TextMeasure,
        body: impl FnOnce(&Rows<'_>, &mut View) -> R,
    ) -> Option<R> {
        let layout = self.layout(Place::Window(window), measure);
        let view = self.windows.view_mut(window)?;
        Some(body(&Rows::new(self.buffers[view.buffer].text(), layout), view))
    }
}
