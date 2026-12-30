//! 編集器の状態。入力の流れは `dispatch`、ファイルのやり取りは `files`、表示は `frame` にある。

use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;

use constants::display::{FALLBACK_COLUMNS, FALLBACK_ROWS};
use text::Wrap;

use crate::command::{CommandSpec, Prefix};
use crate::commands::grep::Grep;
use crate::commands::project::Project;
use crate::commands::{Catalog, Dabbrev, Register, Yank};
use crate::display::Screen;
use crate::event::{Effect, Input, Preedit, Request};
use crate::files::{Opening, Saving};
use crate::host::TextMeasure;
use crate::input::dispatch::{Argument, Step};
use crate::input::key::Chord;
use crate::input::keymap::Keymaps;
use crate::input::mode::Mode;
use crate::input::mouse::Grab;
use crate::memory::Memory;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::doc::Doc;
use crate::model::highlight::Highlights;
use crate::model::kill_ring::KillRing;
use crate::model::marker::Span;
use crate::model::view::View;
use crate::options::{Environment, Options};
use crate::window::layout::{Rect, WindowId};
use crate::window::windows::{Configuration, Windows};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Viewport {
    pub width: f32,
    pub height: f32,
    pub line_height: f32,
}

/// キーボードマクロ。
#[derive(Debug, Default)]
pub(crate) struct Macros {
    /// 記録中の入力。
    pub recording: Option<Vec<Input>>,
    /// いま打っているキー列が、記録の何番目から始まったか。終える操作そのものを記録から除く。
    pub sequence_start: usize,
    pub last: Vec<Input>,
}

#[derive(Debug)]
pub struct Editor {
    pub(crate) options: Options,
    pub(crate) env: Environment,
    pub(crate) keymaps: Keymaps,
    pub(crate) catalog: Catalog,
    pub(crate) buffers: BTreeMap<BufferId, Buffer>,
    /// 最近使った順。
    pub(crate) recent: Vec<BufferId>,
    next_buffer: u32,
    pub(crate) windows: Windows,
    pub(crate) viewport: Viewport,

    pub(crate) kill_ring: KillRing,
    pub(crate) registers: BTreeMap<char, Register>,
    pub(crate) overwrite: bool,
    pub(crate) last_yank: Option<Yank>,
    pub(crate) dabbrev: Option<Dabbrev>,
    pub(crate) macros: Macros,

    pub(crate) echo: Option<String>,
    pub(crate) mode: Mode,
    pub(crate) history: BTreeMap<&'static str, Vec<String>>,
    /// 前に検索した文字と、正規表現か。
    pub(crate) last_search: (String, bool),

    pub(crate) pending: Vec<Chord>,
    pub(crate) argument: Option<Argument>,
    /// `C-q` の後。次の文字をそのまま入れる回数。
    pub(crate) quoting: Option<i64>,
    pub(crate) preedit: Preedit,
    pub(crate) last_command: Option<&'static CommandSpec>,
    /// この入力の後、カーソルが見える所までスクロールする。
    pub(crate) reveal: bool,

    pub(crate) grab: Option<Grab>,
    pub(crate) steps: VecDeque<Step>,
    pub(crate) effects: Vec<Effect>,
    next_request: u64,
    pub(crate) opening: Option<Opening>,
    pub(crate) saving: Vec<Saving>,
    /// 名前を変えている途中のバッファ。
    pub(crate) renaming: Vec<(Request, BufferId)>,
    /// `expand-region` で広げる前の範囲。続けて使う間だけ有効。
    pub(crate) expanded: Vec<Range<usize>>,
    /// `next-error` がたどる一覧。
    pub(crate) results: Option<BufferId>,
    pub(crate) grep: Option<Grep>,
    pub(crate) project: Project,
    pub(crate) memory: Memory,
    /// 後始末で、カーソルを見える所に出すペイン。
    pub(crate) reveals: Vec<WindowId>,
    /// 失敗の理由。`execute` が返す。
    pub(crate) failure: Option<String>,
    /// 飛んだ先。次のキーを打つまで目立たせる。
    pub(crate) locus: Option<(BufferId, Span)>,
    /// ディスク側が変わっていて書けなかった保存。手が空いたら、上書きしてよいか順に尋ねる。
    pub(crate) conflicts: VecDeque<(BufferId, std::path::PathBuf)>,
    /// 書き終わるのを待って終了する。
    pub(crate) quitting: bool,
    pub(crate) highlights: BTreeMap<BufferId, Highlights>,
}

impl Editor {
    pub fn new(options: Options, env: Environment, keymaps: Keymaps) -> Self {
        let scratch = Buffer::scratch(env.line_ending, options.max_undo);
        let id = BufferId(0);
        Self {
            windows: Windows::new(id, &scratch),
            buffers: [(id, scratch)].into(),
            recent: vec![id],
            next_buffer: 1,
            viewport: Viewport { width: FALLBACK_COLUMNS, height: FALLBACK_ROWS, line_height: 1. },
            kill_ring: KillRing::new(options.kill_ring_max),
            options,
            env,
            keymaps,
            catalog: Catalog::default(),
            registers: BTreeMap::new(),
            overwrite: false,
            last_yank: None,
            dabbrev: None,
            macros: Macros::default(),
            echo: None,
            mode: Mode::Edit,
            history: BTreeMap::new(),
            last_search: (String::new(), false),
            pending: Vec::new(),
            argument: None,
            quoting: None,
            preedit: Preedit::default(),
            last_command: None,
            reveal: true,
            grab: None,
            steps: VecDeque::new(),
            effects: Vec::new(),
            next_request: 0,
            opening: None,
            saving: Vec::new(),
            renaming: Vec::new(),
            expanded: Vec::new(),
            results: None,
            grep: None,
            project: Project::default(),
            memory: Memory::default(),
            reveals: Vec::new(),
            failure: None,
            locus: None,
            conflicts: VecDeque::new(),
            quitting: false,
            highlights: BTreeMap::new(),
        }
    }

    // --- 外から見る ---

    pub fn options(&self) -> &Options {
        &self.options
    }

    pub fn set_options(&mut self, options: Options) {
        self.kill_ring.set_max(options.kill_ring_max);
        self.buffers.values_mut().for_each(|b| b.history.set_max(options.max_undo));
        self.options = options;
    }

    pub fn set_keymaps(&mut self, keymaps: Keymaps) {
        self.keymaps = keymaps;
        self.pending.clear();
    }

    pub fn windows(&self) -> &Windows {
        &self.windows
    }

    pub fn view(&self) -> &View {
        self.windows.active_view()
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffers[&self.view().buffer]
    }

    pub fn buffers(&self) -> impl Iterator<Item = (BufferId, &Buffer)> {
        self.buffers.iter().map(|(id, b)| (*id, b))
    }

    pub fn kill_ring(&self) -> &KillRing {
        &self.kill_ring
    }

    /// エコー行の文。
    pub fn message(&self) -> Option<&str> {
        self.echo.as_deref()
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
        self.echo = Some(message.into());
    }

    pub(crate) fn request(&mut self) -> Request {
        self.next_request += 1;
        Request(self.next_request)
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

    pub(crate) fn add_buffer(&mut self, buffer: Buffer) -> BufferId {
        let id = BufferId(self.next_buffer);
        self.next_buffer += 1;
        self.buffers.insert(id, buffer);
        self.recent.push(id);
        id
    }

    /// 名前が重ならないようにする。`main.rs<2>` の形。
    pub(crate) fn unique_name(&self, name: &str, except: Option<BufferId>) -> String {
        let taken = |n: &str| self.buffers.iter().any(|(id, b)| Some(*id) != except && b.name == n);
        if !taken(name) {
            return name.to_owned();
        }
        (2..).map(|n| format!("{name}<{n}>")).find(|n| !taken(n)).unwrap_or_default()
    }

    /// 選んでいるペインにバッファを表示する。
    pub(crate) fn show_buffer(&mut self, id: BufferId) {
        self.remember_point();
        let window = self.windows.active();
        if let Some(buffer) = self.buffers.get(&id) {
            self.windows.show(window, id, buffer);
        }
        self.touch(id);
        self.reveal = true;
    }

    /// 最近使ったものの先頭にする。
    pub(crate) fn touch(&mut self, id: BufferId) {
        if self.recent.first() != Some(&id) {
            self.recent.retain(|b| *b != id);
            self.recent.insert(0, id);
        }
    }

    /// 今のカーソルを、別のペインで開くときのためにバッファへ残す。
    pub(crate) fn remember_point(&mut self) {
        let view = self.windows.active_view();
        if let Some(buffer) = self.buffers.get_mut(&view.buffer) {
            buffer.last_point = view.cursor;
        }
    }

    /// 次に選ぶ候補になる、最近使った別のバッファ。
    pub(crate) fn other_buffer(&self) -> BufferId {
        let current = self.view().buffer;
        self.recent.iter().copied().find(|b| *b != current).unwrap_or(current)
    }

    /// `*scratch*`。消していれば作る。
    pub(crate) fn scratch(&mut self) -> BufferId {
        match self.buffers.iter().find(|(_, b)| b.kind == BufferKind::Scratch) {
            Some((id, _)) => *id,
            None => self.add_buffer(Buffer::scratch(self.env.line_ending, self.options.max_undo)),
        }
    }

    pub(crate) fn buffer_named(&self, name: &str) -> Option<BufferId> {
        self.buffers.iter().find(|(_, b)| b.name == name).map(|(id, _)| *id)
    }

    pub(crate) fn remove_buffer(&mut self, id: BufferId) {
        self.note_places(&[id]);
        self.buffers.remove(&id);
        self.recent.retain(|b| *b != id);
        self.highlights.remove(&id);
        self.registers.retain(|_, r| !matches!(r, Register::Point { buffer, .. } if *buffer == id));
        let instead = match self.recent.first() {
            Some(first) => *first,
            None => self.add_buffer(Buffer::scratch(self.env.line_ending, self.options.max_undo)),
        };
        self.windows.forget(id, instead, &self.buffers[&instead]);
    }

    /// 編集に、表示していないものも含めてすべてのビューを追い付かせる。
    pub(crate) fn follow_edits(&mut self) {
        self.windows.catch_up(&self.buffers);
        for (id, highlights) in &mut self.highlights {
            highlights.catch_up(self.buffers[id].log());
        }
        self.buffers.values_mut().for_each(Buffer::trim_log);
    }

    pub(crate) fn step_windows(&mut self, back: bool) -> bool {
        let (buffers, other) = (&self.buffers, self.recent[0]);
        self.windows.step(back, |id| resolve(buffers, id, other))
    }

    pub(crate) fn restore_windows(&mut self, configuration: Configuration) {
        let (buffers, other) = (&self.buffers, self.recent[0]);
        self.windows.restore(configuration, |id| resolve(buffers, id, other));
    }

    /// ペインを並べる範囲。いちばん下の 1 行はエコー行。
    pub(crate) fn window_area(&self) -> Rect {
        let v = self.viewport;
        Rect { x: 0., y: 0., width: v.width, height: (v.height - v.line_height).max(v.line_height) }
    }

    /// ペインに見える本文の段の数 (端数あり)。モードラインの 1 行を除く。
    pub(crate) fn rows_of(&self, window: WindowId) -> f32 {
        let rects = self.windows.rects(self.window_area());
        let height = rects.iter().find(|(id, _)| *id == window).map_or(0., |(_, r)| r.height);
        (height / self.viewport.line_height - 1.).max(1.)
    }

    /// ペインの本文を出す場所。
    pub(crate) fn screen(&self, window: WindowId, measure: &dyn TextMeasure) -> Screen {
        let rects = self.windows.rects(self.window_area());
        let width = rects.iter().find(|(id, _)| *id == window).map_or(0., |(_, r)| r.width);
        let view = self.windows.view(window).unwrap_or(self.windows.active_view());
        let buffer = &self.buffers[&view.buffer];
        // 折り返すと桁がそろわないので、矩形を選ぶ間は折り返さない
        let wrap = if view.is_rectangle() {
            None
        } else if buffer.visual_line {
            Some(Wrap::Word)
        } else {
            (!buffer.truncate_lines.unwrap_or(!self.options.line_wrapping)).then_some(Wrap::Char)
        };
        Screen {
            rows: self.rows_of(window),
            width: width - self.gutter(buffer, measure),
            wrap,
            tab_width: self.options.tab_width,
        }
    }

    /// コマンドに渡す前置引数。渡したら消える。
    pub(crate) fn take_prefix(&mut self) -> Option<Prefix> {
        self.argument.take().map(|a| a.prefix())
    }
}

/// バッファ。消えていれば `other`。
fn resolve(buffers: &BTreeMap<BufferId, Buffer>, id: BufferId, other: BufferId) -> (BufferId, &Buffer) {
    match buffers.get(&id) {
        Some(buffer) => (id, buffer),
        None => (other, &buffers[&other]),
    }
}

#[expect(clippy::expect_used, reason = "表示しているバッファは消せない (kill が代わりを立てる)")]
fn pane<'a>(windows: &'a mut Windows, buffers: &'a mut BTreeMap<BufferId, Buffer>) -> Doc<'a> {
    let view = windows.active_view_mut();
    let buffer = buffers.get_mut(&view.buffer).expect("shown buffer");
    view.catch_up(buffer);
    Doc { buffer, view }
}
