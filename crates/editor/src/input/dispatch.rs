//! 入力の流れ。キー列を引き、コマンドを選び、足りない引数を尋ねて実行する。

use constants::editing::MAX_REPEAT_BYTES;

use crate::command::{Ask, CommandResult, CommandSpec, Context, Prefix, Source, Traits, repeated};
use crate::commands;
use crate::display::{self, Rows};
use crate::editor::{Editor, Place, Viewport};
use crate::event::{Handled, Input, Outcome, Preedit};
use crate::input::key::{Chord, Key, describe};
use crate::input::keymap::{Layer, Lookup};
use crate::input::mode::Mode;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::listing::Target;
use crate::model::view::View;
use crate::outside::files::OpenPlan;
use crate::outside::host::{Host, TextMeasure};
use crate::window::layout::WindowId;

/// 順に行う仕事。ファイルを開いている間はここで待つ。
#[derive(Debug)]
pub(crate) enum Step {
    /// マクロの 1 打。
    Input(Input),
    Open(OpenPlan),
    /// 残りの回数だけマクロを打つ。本文の合計が `limit` を超えたらやめる。
    Macro {
        times: i64,
        limit: usize,
    },
    /// マクロの終わり。`first` 以後の編集を 1 回の undo にまとめる。
    MacroEnd {
        buffer: BufferId,
        first: u64,
    },
}

impl Editor {
    /// 入力を 1 つ処理する。印字できるキーに割り当てが無ければ `Handled::No` を返すので、
    /// 呼び出し側は続けて `Input::Text` を渡す。
    ///
    /// ファイルを開いている間 (`is_opening`) は、打鍵を渡さない。前のファイルに入ってしまうので、呼び出し側が待たせる。
    pub fn handle(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        let mut handled = Handled::Yes;
        match input {
            Input::Host(event) => self.host_event(event, host),
            Input::Resize { width, height, line_height } => {
                // 離れた所を読んでいるときは、カーソルへ引き戻さない
                let was_visible =
                    self.with_rows(self.windows.focus(), host, |r, view| display::is_cursor_visible(r, view));
                self.display.viewport = Viewport { width, height, line_height: line_height.max(1.) };
                self.display.reveal |= was_visible.unwrap_or(true);
            }
            Input::Scroll { window, rows: n } => {
                _ = self.with_rows(window, host, |rows, view| {
                    view.top = display::clamp(rows, rows.step(&view.top, n));
                })
            }
            Input::ScrollTo { window, progress } => {
                self.with_rows(window, host, |rows, view| display::set_progress(rows, view, progress));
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
            None if self.is_opening() => Outcome::Working,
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

    /// 文字の入力を受け付けるか。受け付けないとき、UI は IME を外す。
    pub fn accepts_text(&self) -> bool {
        let asks_for_a_key =
            self.mode.prompt().is_some_and(|mb| matches!(mb.spec().source, Source::Key | Source::Choice(_)));
        self.keyboard.pending.is_empty()
            && !matches!(self.mode, Mode::Replace(_) | Mode::Jump(_))
            && self.keyboard.argument.is_none()
            && self.keyboard.quoting.is_none()
            && !asks_for_a_key
            // 一覧のキーは文字なので、変換を通すと効かなくなる
            && !(self.mode.is_edit() && self.buffer().is_driven_by_keys())
            && !self.refuses_text()
    }

    fn drain(&mut self, host: &mut dyn Host) {
        while !self.is_opening()
            && let Some(step) = self.keyboard.steps.pop_front()
        {
            match step {
                Step::Input(input) => self.replay(input, host),
                Step::Open(plan) => self.start_opening(plan),
                Step::Macro { times, limit } => self.replay_macro(times, limit),
                Step::MacroEnd { buffer, first } => {
                    if let Some(buffer) = self.buffers.get_mut(buffer) {
                        buffer.history.merge_since(first);
                    }
                }
            }
            // 溜めずに追い付く。続けて多く編集しても、離れたペインが位置を失わない
            self.follow_edits();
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
        let handled = self.take(input, host);
        self.tell_refusals();
        self.display.reveal |= self.whereabouts() != before;
        handled
    }

    /// コマンドを通らない編集も、断ったらその場で知らせる。残すと、次のコマンドのせいになる。
    fn tell_refusals(&mut self) {
        let is_refused = |refused: bool, buffer: &mut Buffer| buffer.take_refusal() | refused;
        if self.buffers.iter_mut().fold(false, is_refused) {
            self.fail(commands::PROTECTED.into());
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
            Input::Preedit(preedit) => self.keyboard.preedit = preedit.checked(),
            Input::Drag { window, x, y } => self.drag(window, (x, y), host),
            Input::Click { window, x, y, extend, clicks } => self.click(window, (x, y), extend, clicks, host),
            Input::Press { window, action } => self.press(window, action, host),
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
        self.ask_about_conflicts(host);
        self.follow_edits();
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
        self.look_around();
        self.keep_watch();
        self.keep_auto_save();
        self.keep_clock(host);
        self.refresh_panels();
        if std::mem::take(&mut self.display.reveal) {
            self.with_rows(self.windows.focus(), host, display::reveal_cursor);
        }
        for window in std::mem::take(&mut self.display.reveals) {
            self.with_rows(window, host, display::reveal_cursor);
        }
        if let Some((window, lines)) = self.display.shown_lines.take() {
            self.with_rows(window, host, |rows, view| display::reveal_lines(rows, view, lines));
        }
        self.align_sides(host);
        self.align_previews(host);
        self.quit_when_ready();
    }

    // --- キー ---

    fn key(&mut self, chord: Chord, host: &mut dyn Host) -> Handled {
        self.notes.echo = None;
        match self.mode.prompt_mut() {
            Some(mb) => mb.notice = None,
            None => self.display.locus = None,
        }
        if self.keyboard.quoting.is_some() {
            return self.quoted_key(chord);
        }
        if self.keyboard.pending.is_empty() {
            if self.keyboard.argument.is_none() && self.mode.prompt().is_none() {
                self.keyboard.macros.begin_sequence();
            }
            if let (Some(argument), Some(c)) = (&mut self.keyboard.argument, chord.printable())
                && argument.push(c)
            {
                self.notes.echo = Some(argument.label());
                return Handled::Yes;
            }
        } else if chord == commands::QUIT_KEY {
            self.keyboard.cancel();
            self.echo("Quit");
            return Handled::Yes;
        }
        self.keyboard.pending.push(chord);
        let (found, layer) = self.keyboard.keymaps.lookup(&self.layers(), &self.keyboard.pending);
        match found {
            Lookup::Prefix => self.notes.echo = Some(describe(&self.keyboard.pending) + "-"),
            Lookup::Command(name) => {
                let name = name.to_owned();
                self.keyboard.pending.clear();
                self.run_bound(&name, layer, host);
            }
            Lookup::Unbound => return self.unbound(host),
        }
        Handled::Yes
    }

    /// キーを引く層。後のものほど優先する。
    fn layers(&self) -> Vec<Layer> {
        let own = self.buffer().layer.filter(|_| self.mode.is_edit());
        let shared = own.filter(|l| self.buffer().kind == BufferKind::Panel && *l != commands::PANEL_LAYER);
        let own = shared.map(|_| commands::PANEL_LAYER).into_iter().chain(own);
        self.mode
            .layers()
            .iter()
            .copied()
            .chain(own)
            .chain(self.diff_layer())
            .chain(self.suggestion_layer())
            .collect()
    }

    fn run_bound(&mut self, name: &str, layer: Layer, host: &mut dyn Host) {
        let Some(spec) = self.catalog.get(name) else {
            self.keyboard.argument = None;
            return self.echo(format!("Unknown command: {name}"));
        };
        if layer == Layer::GLOBAL {
            self.finish_mode();
        }
        if layer == Layer::GLOBAL && self.mode.prompt().is_some() && !spec.traits.contains(Traits::FIELD) {
            self.keyboard.argument = None;
            return self.notice(format!("{name} is not available in the minibuffer"));
        }
        let prefix = self.keyboard.take_prefix();
        self.run(spec, prefix, Vec::new(), host);
    }

    /// 検索や置換の途中なら終えて、本文に戻る。ミニバッファには触らない。
    pub(crate) fn finish_mode(&mut self) {
        self.finish_search();
        if self.mode.prompt().is_none() {
            self.mode = Mode::Edit;
        }
    }

    fn unbound(&mut self, host: &mut dyn Host) -> Handled {
        let keys = std::mem::take(&mut self.keyboard.pending);
        if let [chord] = keys[..] {
            if matches!(self.mode, Mode::Jump(_)) {
                chord.printable().into_iter().for_each(|c| self.type_label(c));
                return Handled::Yes;
            }
            if self.mode.replace().is_some() {
                self.echo("Type y, n, !, . or q");
                return Handled::Yes;
            }
            if chord.printable().is_some() {
                return Handled::No;
            }
            if chord.shift {
                return self.shifted(chord, host);
            }
        }
        self.keyboard.argument = None;
        self.echo(format!("{} is undefined", describe(&keys)));
        Handled::Yes
    }

    /// 割り当ての無い Shift 付きのキーは、Shift なしの動きにする。カーソルの移動なら、動いた範囲を選ぶ。
    fn shifted(&mut self, chord: Chord, host: &mut dyn Host) -> Handled {
        let plain = Chord { shift: false, ..chord };
        let moves = matches!(self.keyboard.keymaps.lookup(&self.layers(), &[plain]), (Lookup::Command(name), _)
            if self.catalog.get(name).is_some_and(|c| c.traits.contains(Traits::FIELD) && !c.traits.contains(Traits::EDITS)));
        if moves && self.doc().region().is_none() {
            let mut doc = self.doc();
            doc.set_mark(doc.cursor());
        }
        self.key(plain, host)
    }

    fn quoted_key(&mut self, chord: Chord) -> Handled {
        let c = match chord.key {
            Key::Char(_) if chord.printable().is_some() => return Handled::No,
            Key::Char(c) if chord.ctrl && c.is_ascii() => char::from(c.to_ascii_uppercase() as u8 & 0x1f),
            Key::Enter => '\n',
            Key::Tab => '\t',
            Key::Escape => '\u{1b}',
            Key::Backspace | Key::Delete => '\u{7f}',
            _ => {
                self.keyboard.quoting = None;
                return Handled::Yes;
            }
        };
        self.insert_quoted(&c.to_string());
        Handled::Yes
    }

    fn insert_quoted(&mut self, s: &str) {
        let count = self.keyboard.quoting.take().unwrap_or(1);
        let mut doc = self.doc();
        if doc.buffer.read_only {
            return self.echo(commands::READ_ONLY);
        }
        match repeated(s, count) {
            Ok(s) => doc.insert(doc.cursor(), &s),
            Err(message) => self.echo(message),
        }
    }

    // --- 文字 ---

    fn text(&mut self, s: &str, host: &mut dyn Host) {
        self.keyboard.preedit = Preedit::default();
        if s.is_empty() {
            return;
        }
        if self.keyboard.quoting.is_some() {
            return self.insert_quoted(s);
        }
        if self.accepts_text() {
            return self.type_text(s, host);
        }
        // キー列の途中や問い合わせ置換では、文字もキーとして扱う
        for c in s.chars() {
            if self.key(Chord::plain(Key::Char(c)), host) == Handled::No {
                self.type_text(c.encode_utf8(&mut [0; 4]), host);
            }
        }
    }

    fn type_text(&mut self, s: &str, host: &mut dyn Host) {
        self.notes.echo = None;
        if self.refuses_text() {
            return self.echo("Press RET to edit this pane");
        }
        let prefix = self.keyboard.take_prefix();
        if self.mode.search().is_some() {
            return self.extend_search(s);
        }
        if let Some(mb) = self.mode.prompt_mut() {
            mb.notice = None;
            let single = mb.spec().source.is_single();
            let mut doc = self.doc();
            let selected = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
            doc.replace(selected, s, crate::model::undo::EditKind::Insert);
            if single {
                self.accept(host);
            }
            return;
        }
        self.finish_mode();
        self.run(&commands::SELF_INSERT, prefix, vec![s.to_owned()], host);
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

    // --- コマンド ---

    /// 足りない引数があれば尋ね、そろっていれば実行する。
    pub(crate) fn run(
        &mut self,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        args: Vec<String>,
        host: &mut dyn Host,
    ) {
        let subject = self.subject();
        self.run_on(subject, spec, prefix, args, host);
    }

    /// カーソルのある行の行き先。
    pub(crate) fn subject(&self) -> Option<Target> {
        self.item_here().map(|item| item.target.clone())
    }

    /// `subject` について実行する。
    pub(crate) fn run_on(
        &mut self,
        subject: Option<Target>,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        args: Vec<String>,
        host: &mut dyn Host,
    ) {
        if spec.traits.contains(Traits::TEXT) {
            self.windows.focus_target();
        }
        if let Err(message) = self.ready(spec, prefix) {
            return self.fail(message);
        }
        match self.fill(subject.as_ref(), spec, prefix, args) {
            Ok(args) => {
                if let Err(message) = self.perform(subject, spec, prefix, &args, host) {
                    self.fail(message);
                }
            }
            Err(args) => self.ask(subject, spec, prefix, args),
        }
    }

    /// 要らない引数を空で埋める。尋ねるものが残れば、そこまでを `Err` で返す。
    pub(crate) fn fill(
        &self,
        subject: Option<&Target>,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        mut args: Vec<String>,
    ) -> Result<Vec<String>, Vec<String>> {
        while let Some(arg) = spec.args.get(args.len()) {
            if (arg.needed)(&Ask { editor: self, command: spec, prefix, args: &args, subject }) {
                return Err(args);
            }
            args.push(String::new());
        }
        Ok(args)
    }

    /// 実行できるか。答えさせてから断らないよう、引数を尋ねる前にも確かめる。
    fn ready(&mut self, spec: &CommandSpec, prefix: Option<Prefix>) -> CommandResult {
        let doc = self.doc();
        let edits = if prefix.is_some() { Traits::EDITS | Traits::PREFIX_EDITS } else { Traits::EDITS };
        if spec.traits.intersects(edits) && doc.buffer.read_only {
            return Err(commands::READ_ONLY.into());
        }
        if spec.traits.contains(Traits::REGION) && doc.region().is_none_or(|r| r.is_empty()) {
            return Err(commands::NO_REGION.into());
        }
        (spec.requires)(self)
    }

    pub(crate) fn perform(
        &mut self,
        subject: Option<Target>,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        args: &[String],
        host: &mut dyn Host,
    ) -> CommandResult {
        self.ready(spec, prefix)?;
        let doc = self.doc();
        if !spec.traits.intersects(Traits::VERTICAL | Traits::TRANSPARENT) {
            doc.view.goal = None;
        }
        let before = spec.traits.contains(Traits::WINDOWS).then(|| self.windows.configuration());
        let previous = self.keyboard.last_command;
        let result = (spec.run)(&mut Context {
            editor: self,
            host,
            prefix,
            args,
            command: spec.name,
            previous,
            subject,
        });
        if let Some(before) = before {
            self.windows.record(before);
        }
        if !spec.traits.contains(Traits::TRANSPARENT) {
            self.keyboard.last_command = Some(spec);
            self.suggest_after(spec);
        }
        if self.doc().buffer.take_refusal() { Err(commands::PROTECTED.into()) } else { result }
    }

    /// 失敗を知らせる。マクロの途中なら残りをやめる。
    pub(crate) fn fail(&mut self, message: String) {
        if let Some(end) = self.keyboard.steps.iter().position(|s| matches!(s, Step::MacroEnd { .. })) {
            self.keyboard.steps.drain(..end);
        }
        self.notes.failure = Some(message.clone());
        self.echo(message);
    }
}
