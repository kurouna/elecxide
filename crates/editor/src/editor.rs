//! 編集器の状態。入力の流れは `dispatch`、ファイルのやり取りは `files`、表示は `frame` にある。

use constants::display::{FALLBACK_COLUMNS, FALLBACK_ROWS};
use serde_json::Value;
use settings::{Setting, Settings};
use text::Wrap;

use crate::commands::{Catalog, Features};
use crate::display::Screen;
use crate::environment::Environment;
use crate::event::{Effect, Store};
use crate::files::Files;
use crate::host::TextMeasure;
use crate::input::keyboard::Keyboard;
use crate::input::keymap::Keymaps;
use crate::input::mode::Mode;
use crate::input::prompt::PromptHistory;
use crate::jobs::Jobs;
use crate::memory::Memory;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::buffers::Buffers;
use crate::model::doc::Doc;
use crate::model::kill_ring::KillRing;
use crate::model::marker::Span;
use crate::model::view::View;
use crate::window::layout::{Rect, WindowId};
use crate::window::windows::{Configuration, Windows};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Viewport {
    pub width: f32,
    pub height: f32,
    pub line_height: f32,
}

/// 画面の見せ方のうち、本文にもペインにも属さないもの。
#[derive(Debug)]
pub(crate) struct Display {
    pub viewport: Viewport,
    /// この入力の後、選んでいるペインを、カーソルが見える所までスクロールする。
    pub reveal: bool,
    /// ほかに、カーソルを見える所に出すペイン。
    pub reveals: Vec<WindowId>,
    /// 飛んだ先。次のキーを打つまで目立たせる。
    pub locus: Option<(BufferId, Span)>,
}

/// 使う人への知らせ。
#[derive(Debug, Default)]
pub(crate) struct Notes {
    pub echo: Option<String>,
    /// 失敗の理由。`execute` が返す。
    pub failure: Option<String>,
}

/// 状態は、それを扱う部品ごとにまとめる。機能だけが使うものは `features` に置く。
#[derive(Debug)]
pub struct Editor {
    /// 読むのは `settings()`、変えるのは `configure()` だけ。
    settings: Settings,
    pub(crate) env: Environment,
    pub(crate) catalog: Catalog,
    pub(crate) buffers: Buffers,
    pub(crate) windows: Windows,
    pub(crate) kill_ring: KillRing,
    pub(crate) memory: Memory,

    pub(crate) mode: Mode,
    pub(crate) prompts: PromptHistory,
    pub(crate) keyboard: Keyboard,
    pub(crate) display: Display,
    pub(crate) notes: Notes,

    pub(crate) files: Files,
    pub(crate) jobs: Jobs,
    pub(crate) features: Features,
    pub(crate) effects: Vec<Effect>,
}

impl Editor {
    pub fn new(settings: Settings, env: Environment, keymaps: Keymaps) -> Self {
        let mut buffers = Buffers::default();
        let id = buffers.add(Buffer::scratch(env.line_ending, settings.max_undo));
        let viewport = Viewport { width: FALLBACK_COLUMNS, height: FALLBACK_ROWS, line_height: 1. };
        Self {
            windows: Windows::new(id, &buffers[id]),
            buffers,
            kill_ring: KillRing::new(settings.kill_ring_max),
            settings,
            env,
            catalog: Catalog::default(),
            memory: Memory::default(),
            mode: Mode::Edit,
            prompts: PromptHistory::default(),
            keyboard: Keyboard { keymaps, ..Keyboard::default() },
            display: Display { viewport, reveal: true, reveals: Vec::new(), locus: None },
            notes: Notes::default(),
            files: Files::default(),
            jobs: Jobs::default(),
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
        self.buffers.iter_mut().for_each(|b| b.history.set_max(settings.max_undo));
        self.settings = settings;
    }

    /// 1 項目を変え、次回も使うように書き残す。値が合わなければ何もしない。
    pub(crate) fn change_setting(&mut self, setting: &Setting, value: Value) {
        let mut settings = self.settings.clone();
        if setting.set(&mut settings, &value).is_some() {
            self.configure(settings);
            self.effects.push(Effect::Remember { store: Store::Settings, key: setting.key, value });
        }
    }

    /// ミニバッファが開いている間だけ、1 項目を変えて見せる。
    pub(crate) fn try_setting(&mut self, setting: &Setting, value: &Value) {
        let mut settings = self.settings.clone();
        if setting.set(&mut settings, value).is_some()
            && let Some(mb) = self.mode.prompt_mut()
        {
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
        self.windows.active_view()
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffers[self.view().buffer]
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

    /// 選んでいるペインにバッファを表示する。
    pub(crate) fn show_buffer(&mut self, id: BufferId) {
        self.remember_point();
        let window = self.windows.active();
        if let Some(buffer) = self.buffers.get(id) {
            self.windows.show(window, id, buffer);
        }
        self.buffers.touch(id);
        self.display.reveal = true;
    }

    /// 今のカーソルを、別のペインで開くときのためにバッファへ残す。
    pub(crate) fn remember_point(&mut self) {
        let view = self.windows.active_view();
        if let Some(buffer) = self.buffers.get_mut(view.buffer) {
            buffer.last_point = view.cursor;
        }
    }

    /// 次に選ぶ候補になる、最近使った別のバッファ。
    pub(crate) fn other_buffer(&self) -> BufferId {
        let current = self.view().buffer;
        self.buffers.recent().find(|b| *b != current).unwrap_or(current)
    }

    /// `*scratch*`。消していれば作る。
    pub(crate) fn scratch(&mut self) -> BufferId {
        let scratch = self.buffers.find(|b| b.kind == BufferKind::Scratch);
        scratch.unwrap_or_else(|| self.add_scratch())
    }

    fn add_scratch(&mut self) -> BufferId {
        self.buffers.add(Buffer::scratch(self.env.line_ending, self.settings().max_undo))
    }

    /// バッファを消す。バッファに付いて回るものは、すべてここで片付ける。
    pub(crate) fn remove_buffer(&mut self, id: BufferId) {
        self.note_places(&[id]);
        self.cancel_jobs_of(id);
        self.buffers.remove(id);
        self.features.forget(id);
        let recent = self.buffers.recent().next();
        let instead = recent.unwrap_or_else(|| self.add_scratch());
        self.windows.forget(id, instead, &self.buffers[instead]);
    }

    /// 範囲を書き換えられなくする。
    pub fn protect(&mut self, id: BufferId, range: std::ops::Range<usize>) {
        self.buffers.get_mut(id).into_iter().for_each(|b| b.protect(range.clone()));
    }

    /// 編集に、表示していないものも含めてすべてのビューを追い付かせる。
    pub(crate) fn follow_edits(&mut self) {
        self.windows.catch_up(&self.buffers);
        self.buffers.iter_mut().for_each(Buffer::settle);
    }

    pub(crate) fn step_windows(&mut self, back: bool) -> bool {
        self.windows.step(back, |id| self.buffers.resolve(id))
    }

    pub(crate) fn restore_windows(&mut self, configuration: Configuration) {
        self.windows.restore(configuration, |id| self.buffers.resolve(id));
    }

    /// ペインを並べる範囲。いちばん下の 1 行はエコー行。
    pub(crate) fn window_area(&self) -> Rect {
        let v = self.display.viewport;
        Rect { x: 0., y: 0., width: v.width, height: (v.height - v.line_height).max(v.line_height) }
    }

    /// ペインに見える本文の段の数 (端数あり)。モードラインの 1 行を除く。
    pub(crate) fn rows_of(&self, window: WindowId) -> f32 {
        let rects = self.windows.rects(self.window_area());
        let height = rects.iter().find(|(id, _)| *id == window).map_or(0., |(_, r)| r.height);
        (height / self.display.viewport.line_height - 1.).max(1.)
    }

    /// ペインの本文を出す場所。
    pub(crate) fn screen(&self, window: WindowId, measure: &dyn TextMeasure) -> Screen {
        let rects = self.windows.rects(self.window_area());
        let width = rects.iter().find(|(id, _)| *id == window).map_or(0., |(_, r)| r.width);
        let view = self.windows.view(window).unwrap_or(self.windows.active_view());
        let buffer = &self.buffers[view.buffer];
        // 折り返すと桁がそろわないので、矩形を選ぶ間は折り返さない
        let wrap = if view.is_rectangle() {
            None
        } else if buffer.visual_line {
            Some(Wrap::Word)
        } else {
            (!buffer.truncate_lines.unwrap_or(!self.settings().line_wrapping)).then_some(Wrap::Char)
        };
        Screen {
            rows: self.rows_of(window),
            width: width - self.gutter(buffer, measure),
            wrap,
            tab_width: self.settings().tab_width,
        }
    }
}

#[expect(clippy::expect_used, reason = "表示しているバッファは消せない (kill が代わりを立てる)")]
fn pane<'a>(windows: &'a mut Windows, buffers: &'a mut Buffers) -> Doc<'a> {
    let view = windows.active_view_mut();
    let buffer = buffers.get_mut(view.buffer).expect("shown buffer");
    view.catch_up(buffer);
    Doc { buffer, view }
}
