//! 編集器の状態。入力の流れは `dispatch`、ファイルのやり取りは `files`、表示は `frame` にある。

use std::collections::BTreeMap;

use constants::display::{FALLBACK_COLUMNS, FALLBACK_ROWS};
use serde_json::Value;
use settings::{Setting, Settings};

use crate::command::Source;
use crate::commands::{Catalog, Expansion, Features};
use crate::environment::Environment;
use crate::event::{Effect, Sizes, Store};
use crate::input::keyboard::Keyboard;
use crate::input::keys::keymap::Keymaps;
use crate::input::mode::Mode;
use crate::input::prompt::PromptHistory;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::buffers::Buffers;
use crate::model::doc::Doc;
use crate::model::kill_ring::KillRing;
use crate::model::marks::Span;
use crate::model::view::View;
use crate::outside::auto_save::AutoSave;
use crate::outside::changes::Changes;
use crate::outside::clock::Clock;
use crate::outside::files::Files;
use crate::outside::host::Host;
use crate::outside::jobs::Jobs;
use crate::outside::memory::Memory;
use crate::outside::projects::Projects;
use crate::outside::registers::Registers;
use crate::outside::session::SavedSession;
use crate::window::layout::WindowId;
use crate::window::windows::{Configuration, Windows};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Viewport {
    pub width: f32,
    pub height: f32,
    pub line_height: f32,
    pub sizes: Sizes,
}

/// 画面の見せ方のうち、本文にもペインにも属さないもの。
#[derive(Debug)]
pub(crate) struct Display {
    pub viewport: Viewport,
    /// この入力の後、選んでいるペインを、カーソルが見える所までスクロールする。
    pub reveal: bool,
    /// ほかに、カーソルを見える所に出すペイン。
    pub reveals: Vec<WindowId>,
    /// 前に描いたときにカーソルの見えていたペインと、その広さと行の高さ。
    pub seen: BTreeMap<WindowId, Option<(crate::display::Screen, f32)>>,
    /// 飛んだ先。次のキーを打つまで目立たせる。
    pub locus: Option<(BufferId, Span)>,
    /// この入力の後、続いた行を見せるペイン。
    pub shown_lines: Option<(WindowId, std::ops::Range<usize>)>,
    pub expansion: Option<Expansion>,
}

/// 使う人への知らせ。
#[derive(Debug, Default)]
pub(crate) struct Notes {
    pub echo: Option<String>,
    /// 失敗の理由。`execute` が返す。
    pub failure: Option<String>,
    /// 日本語入力の状態。ホストが知らせる。
    pub input_method: Option<String>,
}

/// 状態は、それを扱う部品ごとにまとめる。機能だけが使うものは `features` に置く。
#[derive(Debug)]
pub struct Editor {
    /// 読むのは `settings()`、変えるのは `configure()` だけ。
    settings: Settings,
    /// 設定が決まるたびに増える。
    pub(crate) settings_version: u64,
    pub(crate) env: Environment,
    pub(crate) catalog: Catalog,
    pub(crate) buffers: Buffers,
    pub(crate) windows: Windows,
    pub(crate) kill_ring: KillRing,
    pub(crate) memory: Memory,
    pub(crate) registers: Registers,

    pub(crate) mode: Mode,
    pub(crate) prompts: PromptHistory,
    pub(crate) keyboard: Keyboard,
    pub(crate) display: Display,
    pub(crate) notes: Notes,

    pub(crate) files: Files,
    pub(crate) jobs: Jobs,
    pub(crate) projects: Projects,
    pub(crate) clock: Clock,
    pub(crate) auto_save: AutoSave,
    pub(crate) changes: Changes,
    pub(crate) session: SavedSession,
    pub(crate) features: Features,
    pub(crate) effects: Vec<Effect>,
}

impl Editor {
    pub fn new(settings: Settings, env: Environment, keymaps: Keymaps) -> Self {
        let mut buffers = Buffers::default();
        let id = buffers.add(Buffer::scratch(env.line_ending));
        let sizes = Sizes {
            tabs: 1.,
            mode_line: 1.,
            bottom: 1.,
            bottom_margin: 1.,
            text_margin: 1.,
            text_edge: 0.,
            list_line: 1.,
            list_margin: 1.,
        };
        let viewport = Viewport { width: FALLBACK_COLUMNS, height: FALLBACK_ROWS, line_height: 1., sizes };
        Self {
            windows: Windows::new(id, &buffers[id]),
            buffers,
            kill_ring: KillRing::new(settings.kill_ring_max),
            settings,
            env,
            catalog: Catalog::default(),
            memory: Memory::default(),
            registers: Registers::default(),
            mode: Mode::Edit,
            prompts: PromptHistory::default(),
            keyboard: Keyboard { keymaps, ..Keyboard::default() },
            display: Display {
                viewport,
                reveal: true,
                reveals: Vec::new(),
                locus: None,
                shown_lines: None,
                seen: BTreeMap::new(),
                expansion: None,
            },
            notes: Notes::default(),
            files: Files::default(),
            jobs: Jobs::default(),
            projects: Projects::default(),
            settings_version: 0,
            clock: Clock::default(),
            auto_save: AutoSave::default(),
            changes: Changes::default(),
            session: SavedSession::default(),
            features: Features::default(),
            effects: Vec::new(),
        }
    }

    // --- 外から見る ---

    /// 今の設定。ミニバッファで試しているものがあれば、それを重ねたもの。
    pub fn settings(&self) -> &Settings {
        self.mode.prompt().and_then(|mb| mb.trial.as_deref()).unwrap_or(&self.settings)
    }

    /// 決まっている設定。試しているものは含まない。
    pub fn configured(&self) -> &Settings {
        &self.settings
    }

    pub fn configure(&mut self, settings: Settings) {
        self.kill_ring.set_max(settings.kill_ring_max);
        self.settings = settings;
        self.settings_version += 1;
    }

    /// 1 項目を変え、次回も使うように書き残す。値が合わなければ何もしない。
    pub(crate) fn change_setting(&mut self, setting: &'static Setting, value: Value) {
        self.change_settings(vec![(setting, value)]);
    }

    /// 一緒に決まるものを、まとめて変える。
    pub(crate) fn change_settings(&mut self, changes: Vec<(&'static Setting, Value)>) {
        let mut settings = self.settings.clone();
        let fits = |(setting, value): &(&'static Setting, Value)| setting.set(&mut settings, value).is_some();
        let fitting: Vec<_> = changes.into_iter().filter(fits).collect();
        if fitting.is_empty() {
            return;
        }
        self.configure(settings);
        for (setting, value) in fitting {
            self.effects.push(Effect::Remember { store: Store::Settings, key: setting.key, value });
        }
    }

    /// 一覧の設定に 1 つ足す。今の一覧ごと書くと、ほかのウィンドウが足したものを消してしまう。
    pub(crate) fn include_in_setting(&mut self, setting: &'static Setting, item: Value) {
        let mut settings = self.settings.clone();
        let Value::Array(mut all) = setting.get(&settings) else { return };
        all.push(item.clone());
        if setting.set(&mut settings, &Value::Array(all)).is_some() {
            self.configure(settings);
            self.effects.push(Effect::Include { key: setting.key, item });
        }
    }

    /// ミニバッファが開いている間だけ、変えて見せる。
    pub(crate) fn try_settings(&mut self, changes: &[(&'static Setting, Value)]) {
        let mut settings = self.settings.clone();
        let is_changed = changes.iter().filter_map(|(s, value)| s.set(&mut settings, value)).count() > 0;
        if is_changed && let Some(mb) = self.mode.prompt_mut() {
            mb.trial = Some(Box::new(settings));
        }
    }

    pub fn set_keymaps(&mut self, keymaps: Keymaps) {
        self.keyboard.keymaps = keymaps;
        self.keyboard.pending.clear();
    }

    pub fn windows(&self) -> &Windows {
        &self.windows
    }

    pub fn view(&self) -> &View {
        self.windows.focused_view()
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffers[self.view().buffer]
    }

    pub fn buffer_of(&self, id: BufferId) -> Option<&Buffer> {
        self.buffers.get(id)
    }

    pub fn buffers(&self) -> impl Iterator<Item = (BufferId, &Buffer)> {
        self.buffers.iter()
    }

    pub fn kill_ring(&self) -> &KillRing {
        &self.kill_ring
    }

    /// エコー行の文。
    pub fn message(&self) -> Option<&str> {
        self.notes.echo.as_deref()
    }

    /// 増分検索、問い合わせ置換、ラベルでの移動の途中。
    pub fn is_searching(&self) -> bool {
        matches!(self.mode, Mode::Search(_) | Mode::Replace(_) | Mode::Jump(_))
    }

    /// ミニバッファの問いと、打ち込まれた文字。
    pub fn prompt(&self) -> Option<(&str, String)> {
        self.mode.prompt().map(|m| (m.label.as_str(), m.input()))
    }

    /// 決まった文字のどれかで答える問い。間違えて答えると、取り返しがつかないことがある。
    pub fn question(&self) -> Option<&str> {
        let prompt = self.mode.prompt().filter(|m| matches!(m.spec().source, Source::Choice(_)));
        prompt.map(|m| m.label.as_str())
    }

    /// 実行できるコマンド。
    pub fn commands(&self) -> &Catalog {
        &self.catalog
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    // --- 中で使う ---

    pub(crate) fn echo(&mut self, message: impl Into<String>) {
        self.notes.echo = Some(message.into());
    }

    /// 今の入力先。ミニバッファが開いていればその中、なければ選んでいるペイン。
    pub(crate) fn doc(&mut self) -> Doc<'_> {
        match &mut self.mode {
            Mode::Prompt(mb) => Doc { buffer: &mut mb.buffer, view: &mut mb.view },
            _ => pane(&mut self.windows, &mut self.buffers),
        }
    }

    /// 選んでいるペインの本文。ミニバッファが開いていても変わらない。
    pub(crate) fn pane(&mut self) -> Doc<'_> {
        pane(&mut self.windows, &mut self.buffers)
    }

    /// そのペインの本文。
    pub(crate) fn doc_of(&mut self, window: WindowId) -> Option<Doc<'_>> {
        let view = self.windows.view_mut(window)?;
        let buffer = self.buffers.get_mut(view.buffer)?;
        view.catch_up(buffer);
        Some(Doc { buffer, view })
    }

    /// 裏で待っていたことで、画面を替えてよいか。頼んだときのバッファ `from` を選んだまま、問いや検索の途中でもないとき。
    pub(crate) fn may_take_screen(&self, from: BufferId) -> bool {
        self.view().buffer == from && self.mode.is_edit()
    }

    /// 裏で待っていたことを書くときに、カーソルを動かすペイン。本文のペイン、選んでいるペイン、サイドバーの順に探す。
    pub(crate) fn window_on(&self, id: BufferId) -> Option<WindowId> {
        let shown = [Some(self.windows.target()), Some(self.windows.focus()), self.panel_showing(id)];
        shown.into_iter().flatten().find(|w| self.windows.view(*w).is_some_and(|v| v.buffer == id))
    }

    /// 裏で待っていたことを、頼まれたバッファに書く。`window_on` のほかのペインのカーソルは動かさない。
    pub(crate) fn with_doc<R>(&mut self, id: BufferId, write: impl FnOnce(&mut Doc<'_>) -> R) -> Option<R> {
        let window = self.window_on(id);
        let buffer = self.buffers.get_mut(id)?;
        let mut other = View::new(id, buffer);
        let view = window.and_then(|window| self.windows.view_mut(window)).unwrap_or(&mut other);
        view.catch_up(buffer);
        Some(write(&mut Doc { buffer, view }))
    }

    /// 名前のコマンドを、使う人の代わりに始める。足りない引数は尋ねる。
    pub(crate) fn run_named(&mut self, name: &str, args: Vec<String>, host: &mut dyn Host) {
        match self.catalog.get(name) {
            Some(spec) => self.run(spec, None, args, host),
            None => self.fail(format!("Unknown command: {name}")),
        }
    }

    /// 本文のペインにバッファを表示し、そこを選ぶ。
    pub(crate) fn show_buffer(&mut self, id: BufferId) {
        self.windows.focus_target();
        self.remember_point();
        let window = self.windows.target();
        if let Some(buffer) = self.buffers.get(id) {
            self.windows.show(window, id, buffer);
        }
        self.buffers.touch(id);
        self.display.reveal = true;
    }

    /// 今のカーソルを、別のペインで開くときのためにバッファへ残す。
    pub(crate) fn remember_point(&mut self) {
        let view = self.windows.focused_view();
        if let Some(buffer) = self.buffers.get_mut(view.buffer) {
            buffer.last_point = view.cursor;
        }
    }

    /// 見えているペインのカーソルを、どれもバッファへ残す。同じバッファなら、選んでいるペインのもの。
    pub(crate) fn remember_points(&mut self) {
        let target = self.windows.target();
        for id in self.windows.ids().into_iter().filter(|id| *id != target).chain([target]) {
            let Some(view) = self.windows.view(id) else { continue };
            self.buffers.get_mut(view.buffer).into_iter().for_each(|b| b.last_point = view.cursor);
        }
    }

    /// 次に選ぶ候補になる、最近使った別のバッファ。
    pub(crate) fn other_buffer(&self) -> BufferId {
        let current = self.windows.target_view().buffer;
        self.buffers.recent().find(|b| *b != current).unwrap_or(current)
    }

    /// `*scratch*`。消していれば作る。
    pub(crate) fn scratch(&mut self) -> BufferId {
        let scratch = self.buffers.find(|b| b.kind == BufferKind::Scratch);
        scratch.unwrap_or_else(|| self.add_scratch())
    }

    fn add_scratch(&mut self) -> BufferId {
        self.buffers.add(Buffer::scratch(self.env.line_ending))
    }

    /// バッファを消す。バッファに付いて回るものは、すべてここで片付ける。
    pub(crate) fn remove_buffer(&mut self, id: BufferId) {
        self.note_places(&[id]);
        self.cancel_jobs_of(id);
        let guests = self.leave_diff_of(id);
        if let Some(buffer) = self.buffers.get(id) {
            self.registers.close(id, buffer);
        }
        self.buffers.remove(id);
        self.features.forget(id);
        self.files.forget(id);
        let recent = self.buffers.recent().next();
        let instead = recent.unwrap_or_else(|| self.add_scratch());
        self.windows.forget(id, instead, &self.buffers[instead]);
        self.close_guests(&guests);
    }

    /// 範囲を書き換えられなくする。
    pub fn protect(&mut self, id: BufferId, range: std::ops::Range<usize>) {
        self.buffers.get_mut(id).into_iter().for_each(|b| b.protect(range.clone()));
    }

    /// 編集に、表示していないものも含めてすべてのビューを追い付かせる。
    pub(crate) fn follow_edits(&mut self) {
        self.windows.catch_up(&self.buffers);
        self.registers.catch_up(&self.buffers);
        self.features.follow_edits(&self.buffers);
        self.buffers.iter_mut().for_each(|(_, buffer)| buffer.settle());
    }

    pub(crate) fn step_windows(&mut self, back: bool) -> bool {
        self.windows.step(back, |id| self.buffers.resolve(id))
    }

    pub(crate) fn restore_windows(&mut self, configuration: Configuration) {
        self.windows.restore(configuration, |id| self.buffers.resolve(id));
    }
}

#[expect(clippy::expect_used, reason = "表示しているバッファは消せない (kill が代わりを立てる)")]
fn pane<'a>(windows: &'a mut Windows, buffers: &'a mut Buffers) -> Doc<'a> {
    let view = windows.focused_view_mut();
    let buffer = buffers.get_mut(view.buffer).expect("shown buffer");
    view.catch_up(buffer);
    Doc { buffer, view }
}
