//! 入力の流れ。キー列を引き、コマンドを選び、足りない引数を尋ねて実行する。

use constants::editing::{MAX_REPEAT_BYTES, PROMPT_HISTORY_MAX};

use crate::command::{CommandResult, CommandSpec, Context, Prefix, Source, Traits, repeated};
use crate::commands;
use crate::display::{self, Rows};
use crate::editor::{Editor, Viewport};
use crate::event::{Effect, Handled, Input, Preedit};
use crate::files::OpenPlan;
use crate::host::{Host, TextMeasure};
use crate::input::completion;
use crate::input::key::{Chord, Key, describe};
use crate::input::keymap::{Layer, Lookup};
use crate::input::minibuffer::{Listing, Minibuffer};
use crate::input::mode::Mode;
use crate::model::buffer::BufferId;
use crate::model::view::View;
use crate::paths;
use crate::window::layout::WindowId;

/// 順に行う仕事。ファイルを開いている間はここで待つ。
#[derive(Debug)]
pub(crate) enum Step {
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

/// 組み立て中の前置引数。
#[derive(Clone, Debug)]
pub(crate) struct Argument {
    base: Prefix,
    digits: String,
    /// 数を打ち終えた (`C-u 4 C-u`)。次の数字は文字として扱う。
    closed: bool,
}

impl Argument {
    /// `C-u` を押した。押すたびに 4 倍、数を打った後なら数を確定する。
    pub fn universal(previous: Option<Prefix>) -> Self {
        let (base, closed) = match previous {
            None => (Prefix::Universal(4), false),
            Some(Prefix::Universal(n)) => (Prefix::Universal(n.saturating_mul(4)), false),
            Some(number) => (number, true),
        };
        Self { base, digits: String::new(), closed }
    }

    fn push(&mut self, c: char) -> bool {
        let accepted = !self.closed && (c.is_ascii_digit() || c == '-' && self.digits.is_empty());
        if accepted {
            self.digits.push(c);
        }
        accepted
    }

    pub fn prefix(&self) -> Prefix {
        match self.digits.as_str() {
            "" => self.base,
            "-" => Prefix::Number(-1),
            digits => Prefix::Number(digits.parse().unwrap_or(i64::MAX)),
        }
    }

    pub fn label(&self) -> String {
        match (self.digits.as_str(), self.base) {
            ("", Prefix::Universal(n) | Prefix::Number(n)) => format!("C-u {n}"),
            (digits, _) => format!("C-u {digits}"),
        }
    }
}

impl Editor {
    /// 入力を 1 つ処理する。印字できるキーに割り当てが無ければ `Handled::No` を返すので、
    /// 呼び出し側は続けて `Input::Text` を渡す。
    pub fn handle(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        let mut handled = Handled::Yes;
        match input {
            Input::Host(event) => self.host_event(event, host),
            Input::Resize { width, height, line_height } => {
                // 離れた所を読んでいるときは、カーソルへ引き戻さない
                let was_visible = self
                    .with_rows(self.windows.active(), host, |r, view| display::is_cursor_visible(r, view));
                self.viewport = Viewport { width, height, line_height: line_height.max(1.) };
                self.reveal |= was_visible.unwrap_or(true);
            }
            Input::Scroll { window, rows: n } => {
                _ = self.with_rows(window, host, |rows, view| {
                    view.top = display::clamp(rows, rows.step(view.top, n));
                })
            }
            Input::ScrollTo { window, progress } => {
                self.with_rows(window, host, |rows, view| display::set_progress(rows, view, progress));
            }
            Input::Key(chord) if self.opening.is_some() && chord == commands::QUIT_KEY => {
                self.cancel_opening()
            }
            Input::Key(chord) if self.opening.is_some() && chord.printable().is_some() => return Handled::No,
            input => {
                if let Some(recording) = &mut self.macros.recording {
                    recording.push(input.clone());
                }
                if self.opening.is_some() {
                    self.steps.push_back(Step::Input(input));
                } else {
                    handled = self.step(input, host);
                }
            }
        }
        self.drain(host);
        self.settle(host);
        handled
    }

    /// 名前でコマンドを実行する。足りない引数があれば、ミニバッファで尋ねる。
    pub fn execute(&mut self, name: &str, prefix: Option<Prefix>, args: Vec<String>, host: &mut dyn Host) {
        match self.catalog.get(name) {
            Some(spec) => self.run(spec, prefix, args, host),
            None => self.echo(format!("Unknown command: {name}")),
        }
        self.drain(host);
        self.settle(host);
    }

    /// カーソルと選択を置く。`mark` があれば、そこからカーソルまでを選ぶ。
    pub fn select(&mut self, mark: Option<usize>, cursor: usize, host: &mut dyn Host) {
        let mut doc = self.doc();
        doc.clear_mark();
        if let Some(mark) = mark {
            doc.set_mark(mark);
        }
        doc.set_cursor(cursor);
        self.reveal = true;
        self.settle(host);
    }

    /// 文字の入力を受け付けるか。受け付けないとき、UI は IME を外す。
    pub fn accepts_text(&self) -> bool {
        let asks_for_a_key =
            self.mode.prompt().is_some_and(|mb| matches!(mb.spec().source, Source::Key | Source::Choice(_)));
        self.pending.is_empty()
            && self.mode.replace().is_none()
            && self.argument.is_none()
            && self.quoting.is_none()
            && !asks_for_a_key
    }

    fn drain(&mut self, host: &mut dyn Host) {
        while self.opening.is_none()
            && let Some(step) = self.steps.pop_front()
        {
            match step {
                Step::Input(input) => _ = self.step(input, host),
                Step::Open(plan) => self.start_opening(plan),
                Step::Macro { times, limit } => self.replay_macro(times, limit),
                Step::MacroEnd { buffer, first } => {
                    if let Some(buffer) = self.buffers.get_mut(&buffer) {
                        buffer.history.merge_since(first);
                    }
                }
            }
            // 溜めずに追い付く。続けて多く編集しても、離れたペインが位置を失わない
            self.follow_edits();
        }
    }

    /// 開いている本文の合計。
    pub(crate) fn text_bytes(&self) -> usize {
        self.buffers.values().map(|b| b.text().len()).sum()
    }

    /// 1 回分を積む。残りは打ち終えてから積むので、回数が多くても溜まらない。
    fn replay_macro(&mut self, times: i64, limit: usize) {
        if times < 1 {
            return;
        }
        if self.text_bytes() > limit {
            return self.echo(format!("Macro stopped: it added over {MAX_REPEAT_BYTES} bytes"));
        }
        self.steps.push_front(Step::Macro { times: times - 1, limit });
        for input in self.macros.last.iter().rev() {
            self.steps.push_front(Step::Input(input.clone()));
        }
    }

    fn step(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        self.reveal = true;
        match input {
            Input::Key(chord) => {
                self.grab = None;
                return self.key(chord, host);
            }
            Input::Text(s) => {
                self.grab = None;
                self.text(&s, host);
            }
            Input::Preedit(preedit) => self.preedit = preedit,
            Input::Drag { window, x, y } => self.drag(window, (x, y), host),
            Input::Click { window, x, y, extend, clicks } => self.click(window, (x, y), extend, clicks, host),
            // 残りは `handle` が受ける
            Input::Host(_) | Input::Resize { .. } | Input::Scroll { .. } | Input::ScrollTo { .. } => {}
        }
        Handled::Yes
    }

    /// 入力の後始末。見えているビューを今の本文に合わせ、カーソルを見える所に置く。
    fn settle(&mut self, host: &mut dyn Host) {
        self.ask_about_conflicts(host);
        self.follow_edits();
        if std::mem::take(&mut self.reveal) {
            let composing = self.composing().to_owned();
            self.with_rows(self.windows.active(), host, |rows, view| {
                // 変換中の文字で伸びる段も見せる
                let row = rows.row_at(view.cursor);
                let before = rows.text.slice(row.range.start..view.cursor);
                let below = if composing.is_empty() { 0 } else { rows.breaks(&(before + &*composing)).len() };
                display::reveal_cursor(rows, view, below);
            });
        }
        self.refresh_minibuffer();
        if self.quitting && self.saving.is_empty() {
            self.quitting = false;
            self.effects.push(Effect::Quit);
        }
    }

    // --- キー ---

    fn key(&mut self, chord: Chord, host: &mut dyn Host) -> Handled {
        self.echo = None;
        if let Some(mb) = self.mode.prompt_mut() {
            mb.notice = None;
        }
        if self.quoting.is_some() {
            return self.quoted_key(chord);
        }
        if self.pending.is_empty() {
            if self.argument.is_none()
                && self.mode.prompt().is_none()
                && let Some(recording) = &self.macros.recording
            {
                self.macros.sequence_start = recording.len().saturating_sub(1);
            }
            if let (Some(argument), Some(c)) = (&mut self.argument, chord.printable())
                && argument.push(c)
            {
                self.echo = Some(argument.label());
                return Handled::Yes;
            }
        } else if chord == commands::QUIT_KEY {
            self.cancel_keys();
            self.echo("Quit");
            return Handled::Yes;
        }
        self.pending.push(chord);
        let (found, layer) = self.keymaps.lookup(self.mode.layers(), &self.pending);
        match found {
            Lookup::Prefix => self.echo = Some(describe(&self.pending) + "-"),
            Lookup::Command(name) => {
                let name = name.to_owned();
                self.pending.clear();
                self.run_bound(&name, layer, host);
            }
            Lookup::Unbound => return self.unbound(host),
        }
        Handled::Yes
    }

    pub(crate) fn cancel_keys(&mut self) {
        self.pending.clear();
        self.argument = None;
        self.quoting = None;
    }

    fn run_bound(&mut self, name: &str, layer: Layer, host: &mut dyn Host) {
        let Some(spec) = self.catalog.get(name) else {
            self.argument = None;
            return self.echo(format!("Unknown command: {name}"));
        };
        if layer == Layer::Global {
            self.finish_mode();
        }
        if layer == Layer::Global && self.mode.prompt().is_some() && !spec.traits.contains(Traits::FIELD) {
            self.argument = None;
            return self.notice(format!("{name} is not available in the minibuffer"));
        }
        let prefix = self.take_prefix();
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
        let keys = std::mem::take(&mut self.pending);
        if let [chord] = keys[..] {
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
        self.argument = None;
        self.echo(format!("{} is undefined", describe(&keys)));
        Handled::Yes
    }

    /// 割り当ての無い Shift 付きのキーは、Shift なしの動きにする。カーソルの移動なら、動いた範囲を選ぶ。
    fn shifted(&mut self, chord: Chord, host: &mut dyn Host) -> Handled {
        let plain = Chord { shift: false, ..chord };
        let moves = matches!(self.keymaps.lookup(self.mode.layers(), &[plain]), (Lookup::Command(name), _)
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
                self.quoting = None;
                return Handled::Yes;
            }
        };
        self.insert_quoted(&c.to_string());
        Handled::Yes
    }

    fn insert_quoted(&mut self, s: &str) {
        let count = self.quoting.take().unwrap_or(1);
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
        self.preedit = Preedit::default();
        if s.is_empty() {
            return;
        }
        if self.quoting.is_some() {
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
        self.echo = None;
        let prefix = self.take_prefix();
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
    fn with_rows<R>(
        &mut self,
        window: WindowId,
        measure: &dyn TextMeasure,
        body: impl FnOnce(&Rows<'_>, &mut View) -> R,
    ) -> Option<R> {
        let screen = self.screen(window, measure);
        let view = self.windows.view_mut(window)?;
        Some(body(&Rows::new(self.buffers[&view.buffer].text(), screen, measure), view))
    }

    // --- コマンド ---

    /// 足りない引数があれば尋ね、そろっていれば実行する。
    pub(crate) fn run(
        &mut self,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        mut args: Vec<String>,
        host: &mut dyn Host,
    ) {
        if let Err(message) = self.ready(spec) {
            return self.fail(message);
        }
        while let Some(arg) = spec.args.get(args.len()) {
            if (arg.needed)(self, prefix, &args) {
                return self.ask(spec, prefix, args);
            }
            args.push(String::new());
        }
        if let Err(message) = self.perform(spec, prefix, &args, host) {
            self.fail(message);
        }
    }

    /// 実行できるか。答えさせてから断らないよう、引数を尋ねる前にも確かめる。
    fn ready(&mut self, spec: &CommandSpec) -> CommandResult {
        let doc = self.doc();
        if spec.traits.contains(Traits::EDITS) && doc.buffer.read_only {
            return Err(commands::READ_ONLY.into());
        }
        if spec.traits.contains(Traits::REGION) && doc.region().is_none_or(|r| r.is_empty()) {
            return Err(commands::NO_REGION.into());
        }
        Ok(())
    }

    fn perform(
        &mut self,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        args: &[String],
        host: &mut dyn Host,
    ) -> CommandResult {
        self.ready(spec)?;
        let doc = self.doc();
        if !spec.traits.intersects(Traits::VERTICAL | Traits::TRANSPARENT) {
            doc.view.goal = None;
        }
        let before = spec.traits.contains(Traits::WINDOWS).then(|| self.windows.configuration());
        let previous = self.last_command;
        let result =
            (spec.run)(&mut Context { editor: self, host, prefix, args, command: spec.name, previous });
        if let Some(before) = before {
            self.windows.record(before);
        }
        if !spec.traits.contains(Traits::TRANSPARENT) {
            self.last_command = Some(spec);
        }
        result
    }

    /// 失敗を知らせる。マクロの途中なら残りをやめる。
    pub(crate) fn fail(&mut self, message: String) {
        if let Some(end) = self.steps.iter().position(|s| matches!(s, Step::MacroEnd { .. })) {
            self.steps.drain(..end);
        }
        self.echo(message);
    }

    // --- ミニバッファ ---

    fn ask(&mut self, spec: &'static CommandSpec, prefix: Option<Prefix>, args: Vec<String>) {
        let arg = &spec.args[args.len()];
        let label = (arg.label)(self, &args);
        let initial = (arg.initial)(self);
        self.mode = Mode::Prompt(Box::new(Minibuffer {
            prefix,
            previous: self.last_command,
            recorded_at: self.macros.sequence_start,
            ..Minibuffer::new(spec, args, label, initial)
        }));
    }

    pub(crate) fn notice(&mut self, message: impl Into<String>) {
        if let Some(mb) = self.mode.prompt_mut() {
            mb.notice = Some(message.into());
        }
    }

    pub(crate) fn close_minibuffer(&mut self) {
        if let Some(mb) = self.mode.take_prompt() {
            self.last_command = mb.previous;
            self.macros.sequence_start = mb.recorded_at;
        }
    }

    /// 打ち込んだ内容で確定する。受け付けられなければ、理由を出して開いたままにする。
    pub(crate) fn accept(&mut self, host: &mut dyn Host) {
        let Some(mb) = self.mode.prompt() else { return };
        let (typed, selected) = (mb.input(), mb.selected().map(str::to_owned));
        let value = match mb.spec().source {
            Source::Text => Ok(typed),
            Source::Char | Source::Key if typed.is_empty() => Err("Type a character".into()),
            Source::Char | Source::Key => Ok(typed),
            Source::Choice(choices) => {
                let answer = typed.to_lowercase();
                if answer.chars().count() == 1 && choices.contains(&answer) {
                    Ok(answer)
                } else {
                    let choices: Vec<_> = choices.chars().map(String::from).collect();
                    self.mode.prompt_mut().into_iter().for_each(|m| m.set_input(""));
                    Err(format!("Please answer {}", choices.join(" or ")))
                }
            }
            Source::OneOf(all) => selected.map_or_else(
                || completion::resolve(all.iter().copied(), &typed).map(str::to_owned).map_err(str::to_owned),
                Ok,
            ),
            Source::Command => selected.map_or_else(
                || {
                    completion::resolve(self.catalog.names(), &typed)
                        .map(str::to_owned)
                        .map_err(str::to_owned)
                },
                Ok,
            ),
            Source::Buffer => Ok(selected.unwrap_or(typed)),
            Source::File => match selected {
                Some(name) => {
                    let path = paths::split_name(&typed).0.to_owned() + &name;
                    if name.ends_with(std::path::is_separator) {
                        // フォルダは開かずに、その中へ入る
                        self.mode.prompt_mut().into_iter().for_each(|m| m.set_input(&path));
                        return;
                    }
                    Ok(path)
                }
                None => Ok(typed),
            },
        };
        let Some(mb) = self.mode.prompt() else { return };
        let value = match value.and_then(|v| (mb.spec().check)(self, &mb.args, v)) {
            Ok(value) => value,
            Err(reason) => return self.notice(reason),
        };
        let Some(mb) = self.mode.take_prompt() else { return };
        self.last_command = mb.previous;
        self.macros.sequence_start = mb.recorded_at;
        if let Some(kind) = history_kind(mb.spec().source)
            && !value.is_empty()
        {
            let history = self.history.entry(kind).or_default();
            history.retain(|h| *h != value);
            history.insert(0, value.clone());
            history.truncate(PROMPT_HISTORY_MAX);
        }
        let Minibuffer { command, prefix, mut args, .. } = mb;
        args.push(value);
        self.run(command, prefix, args, host);
    }

    /// 履歴をたどる。`older` なら古い方へ。
    pub(crate) fn recall(&mut self, older: bool) -> CommandResult {
        let Some(mb) = self.mode.prompt_mut() else { return Ok(()) };
        let history = history_kind(mb.spec().source).and_then(|k| self.history.get(k));
        let next = match (mb.history_at, older) {
            (None, true) => 0,
            (Some(at), true) => at + 1,
            (None | Some(0), false) => return Err("End of history; no next item".into()),
            (Some(at), false) => at - 1,
        };
        let item = history.and_then(|h| h.get(next)).ok_or("Beginning of history; no preceding item")?;
        mb.set_input(item);
        mb.history_at = Some(next);
        Ok(())
    }

    /// 打ち込んだ内容が変わっていれば、候補を作り直す。
    pub(crate) fn refresh_minibuffer(&mut self) {
        let Some(mb) = self.mode.prompt() else { return };
        let version = mb.buffer.log().seq();
        if mb.completed_at == Some(version) {
            return;
        }
        let typed = mb.input();
        let owned = |found: Vec<&str>| found.into_iter().map(str::to_owned).collect::<Vec<_>>();
        let candidates = match mb.spec().source {
            Source::Text | Source::Char | Source::Key | Source::Choice(_) => Vec::new(),
            Source::OneOf(all) => owned(completion::filter(all.iter().copied(), &typed)),
            Source::Command => owned(completion::filter(self.catalog.names(), &typed)),
            Source::Buffer => {
                // 今のバッファは最後に回す。選びたいのはたいてい別のバッファ
                let current = self.view().buffer;
                let mut order: Vec<_> = self.recent.iter().filter(|b| **b != current).collect();
                order.push(&current);
                owned(completion::filter(order.iter().map(|b| self.buffers[b].name.as_str()), &typed))
            }
            Source::File => self.file_candidates(&typed),
        };
        if let Some(mb) = self.mode.prompt_mut() {
            mb.candidates = candidates;
            mb.selected = None;
            mb.completed_at = Some(version);
        }
    }

    fn file_candidates(&mut self, typed: &str) -> Vec<String> {
        let (dir, name) = paths::split_name(typed);
        if paths::is_network(dir) {
            return Vec::new();
        }
        let dir = paths::resolve(dir, &self.base_dir(), &self.env);
        let Some(mb) = self.mode.prompt() else { return Vec::new() };
        if mb.listing.as_ref().is_none_or(|l| l.dir != dir) {
            let request = self.request();
            self.effects.push(Effect::List { request, dir: dir.clone() });
            if let Some(mb) = self.mode.prompt_mut() {
                mb.listing = Some(Listing { dir, request, entries: Vec::new() });
            }
            return Vec::new();
        }
        let needle = name.to_lowercase();
        let listing = mb.listing.iter().flat_map(|l| &l.entries);
        listing
            .filter(|e| e.name.to_lowercase().starts_with(&needle))
            .map(
                |e| {
                    if e.is_dir { format!("{}{}", e.name, std::path::MAIN_SEPARATOR) } else { e.name.clone() }
                },
            )
            .collect()
    }
}

/// 履歴を分ける単位。
fn history_kind(source: Source) -> Option<&'static str> {
    match source {
        Source::Text => Some("text"),
        Source::Command => Some("command"),
        Source::Buffer => Some("buffer"),
        Source::File => Some("file"),
        Source::Char | Source::Key | Source::Choice(_) | Source::OneOf(_) => None,
    }
}
