//! 編集器の状態。入力の流れは `dispatch`、ファイルのやり取りは `files`、表示は `frame` にある。

use std::rc::Rc;

use constants::display::{
    BOTTOM_LINES, FALLBACK_COLUMNS, FALLBACK_ROWS, MODE_LINE_LINES, TAB_BAR_LINES, TEXT_EDGE,
};
use constants::preview::MAX_COLUMNS;
use document::Form;
use serde_json::Value;
use settings::{Setting, Settings};
use style::Face;
use text::Wrap;

use crate::commands::{Catalog, Expansion, Features};
use crate::display::blocks::{BlockRow, Blocks, Side};
use crate::display::form::fit_pictures;
use crate::display::{Inline, Layout, Screen};
use crate::event::{Effect, Store};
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
use crate::outside::environment::Environment;
use crate::outside::files::Files;
use crate::outside::host::{Host, Measure, TextMeasure};
use crate::outside::jobs::Jobs;
use crate::outside::memory::Memory;
use crate::outside::projects::Projects;
use crate::outside::session::SavedSession;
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
            display: Display {
                viewport,
                reveal: true,
                reveals: Vec::new(),
                locus: None,
                shown_lines: None,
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

    /// 裏で待っていたことを書くときに、カーソルを動かすペイン。本文のペイン、選んでいるペイン、サイドバーの順に探す。
    pub(crate) fn window_on(&self, id: BufferId) -> Option<WindowId> {
        let shown =
            [Some(self.windows.target()), Some(self.windows.focus()), self.features.panels.pane_of(id)];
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
        self.buffers.iter_mut().for_each(|(_, buffer)| buffer.settle());
    }

    pub(crate) fn step_windows(&mut self, back: bool) -> bool {
        self.windows.step(back, |id| self.buffers.resolve(id))
    }

    pub(crate) fn restore_windows(&mut self, configuration: Configuration) {
        self.windows.restore(configuration, |id| self.buffers.resolve(id));
    }

    /// いちばん下の、エコー行とミニバッファ。
    pub(crate) fn bottom_rect(&self) -> Rect {
        let v = self.display.viewport;
        let height = (v.line_height * BOTTOM_LINES).round();
        Rect { x: 0., y: v.height - height, width: v.width, height }
    }

    /// ペインを並べる範囲。いちばん下の行を除いた残り。
    pub(crate) fn window_area(&self) -> Rect {
        let bottom = self.bottom_rect();
        Rect { x: 0., y: 0., width: bottom.width, height: bottom.y.max(self.display.viewport.line_height) }
    }

    /// タブの帯の高さ。出していなければ 0。
    pub(crate) fn header_height(&self) -> f32 {
        if self.settings().show_file_tabs { self.display.viewport.line_height * TAB_BAR_LINES } else { 0. }
    }

    pub(crate) fn rects(&self) -> Vec<(WindowId, Rect)> {
        self.windows.rects(self.window_area(), self.header_height())
    }

    /// ペインのうち、本文の段が並ぶ所。
    ///
    /// モードラインは下に置く。サイドバーは縦に積むので、下に置くと次のサイドバーの題に見える。だから上に置く。
    pub(crate) fn body(&self, window: WindowId) -> Rect {
        let line = (self.display.viewport.line_height * MODE_LINE_LINES).round();
        let rect =
            self.rects().into_iter().find(|(id, _)| *id == window).map_or_else(Rect::default, |(_, r)| r);
        let is_panel =
            self.windows.view(window).is_some_and(|v| self.buffers[v.buffer].kind == BufferKind::Panel);
        let y = if is_panel { rect.y + line } else { rect.y };
        Rect { y, height: (rect.height - line).max(0.), ..rect }
    }

    /// 本文の上と下の余白。
    pub(crate) fn edge(&self) -> f32 {
        (self.display.viewport.line_height * TEXT_EDGE).round()
    }

    /// 文字を打つ所。
    pub(crate) fn input_place(&self) -> Place {
        if self.mode.prompt().is_some() { Place::Field } else { Place::Window(self.windows.focus()) }
    }

    /// 本文を段に並べる材料。
    pub(crate) fn layout<'a>(&self, place: Place, measure: &'a dyn TextMeasure) -> Layout<'a> {
        let window = match place {
            Place::Window(window) => window,
            Place::Field => self.windows.focus(),
        };
        let body = self.body(window);
        let view = self.windows.view(window).unwrap_or(self.windows.focused_view());
        let buffer = &self.buffers[view.buffer];
        let fonts = if place == Place::Field { &[][..] } else { &buffer.fonts };
        let measure = Measure::new(measure, fonts);
        let form = buffer.form().filter(|_| place != Place::Field);
        let mut gutter = self.gutter(buffer, view, &*measure);
        let mut width = body.width - gutter - self.right_margin(&*measure);
        if form.is_some() {
            let most = MAX_COLUMNS * measure.advance("0");
            // 半端な所に置くと、文字がにじむ
            gutter += ((width - most).max(0.) / 2.).floor();
            width = width.min(most);
        }
        // 折り返すと桁がそろわないので、矩形を選ぶ間は折り返さない
        // 比べている間も、左右の行がずれるので折り返さない
        let is_aligned = view.is_rectangle() || view.line_marks.is_some();
        let wrap = if place == Place::Field || is_aligned || buffer.is_panel_list() {
            None
        } else if buffer.visual_line || form.is_some() {
            Some(Wrap::Word)
        } else {
            (!buffer.truncate_lines.unwrap_or(!self.settings().line_wrapping)).then_some(Wrap::Char)
        };
        let (edge, line_height) = (self.edge(), self.display.viewport.line_height);
        let screen = Screen {
            rows: ((body.height - edge * 2.) / line_height).max(1.),
            edge: edge / line_height,
            gutter,
            width: if place == Place::Field { self.field(&*measure).1 } else { width },
            wrap,
            tab_width: self.settings().tab_width,
        };
        let column = measure.advance("0");
        let fit = |form: &Rc<Form>| fit_pictures(form, column, &screen, line_height);
        let pictures = form.map(fit).unwrap_or_default();
        let blocks = match place {
            Place::Field => Rc::default(),
            Place::Window(_) if pictures.is_empty() => view.added.placed(buffer),
            // 絵の 2 段目からは、本文に無い段
            Place::Window(_) => Rc::new(Blocks::new(pictures.iter().map(|p| {
                let rows = vec![BlockRow::default(); p.rows - 1];
                (p.line, Side::Below, rows.into())
            }))),
        };
        Layout { measure, screen, inlines: self.inlines(place), blocks, form: form.cloned(), pictures }
    }

    /// 本文に差し込んで見せる文字。
    fn inlines(&self, place: Place) -> Vec<Inline> {
        let preedit = &self.keyboard.preedit;
        if place != self.input_place() {
            return Vec::new();
        }
        if let Some(rest) = self.suggestion() {
            let spans = vec![(0..rest.len(), Face::Suggestion)];
            return vec![Inline { at: self.view().cursor, over: 0, text: rest.into(), spans, caret: None }];
        }
        if preedit.text.is_empty() {
            return Vec::new();
        }
        let len = preedit.text.len();
        let target = preedit.target.clone();
        let caret = target.as_ref().map_or(len, |t| t.start);
        let spans = [(0..len, Face::Preedit)].into_iter().chain(target.map(|t| (t, Face::PreeditTarget)));
        let at = self.mode.prompt().map_or(self.view().cursor, |mb| mb.view.cursor);
        let over = match &self.keyboard.rewrite {
            Some(rewrite) => self.rewritten(rewrite).map_or(0, |range| range.len()),
            None => 0,
        };
        vec![Inline { at, over, text: preedit.text.clone(), spans: spans.collect(), caret: Some(caret) }]
    }

    /// ペインに、本文に無い段を足して見せる。同じ `owner` が前に足したものは消える。
    pub fn set_blocks(&mut self, window: WindowId, owner: &'static str, blocks: Vec<Block>) {
        let Some(view) = self.windows.view_mut(window) else { return };
        let Some(buffer) = self.buffers.get_mut(view.buffer) else { return };
        let place = |b: Block| {
            let start = buffer.text().line_start(b.line.min(buffer.text().line_count() - 1));
            (buffer.marker(start), b.side, b.rows.into())
        };
        view.added.replace(owner, blocks.into_iter().map(place));
    }
}

/// 本文を見せる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Window(WindowId),
    /// ミニバッファの入力欄。
    Field,
}

/// 行の前か後ろに足す段。
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// 0 から始まる行の番号。
    pub line: usize,
    pub side: Side,
    pub rows: Vec<BlockRow>,
}

#[expect(clippy::expect_used, reason = "表示しているバッファは消せない (kill が代わりを立てる)")]
fn pane<'a>(windows: &'a mut Windows, buffers: &'a mut Buffers) -> Doc<'a> {
    let view = windows.focused_view_mut();
    let buffer = buffers.get_mut(view.buffer).expect("shown buffer");
    view.catch_up(buffer);
    Doc { buffer, view }
}
