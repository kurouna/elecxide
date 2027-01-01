//! レジスタ。文字、位置、画面の分け方を、1 文字の名前で覚える。次に起動したときも残す。
//!
//! 位置と分け方は、開いているファイルなら本文の編集に付いて動き、閉じたファイルなら行と桁で覚える。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use constants::editing::{KEPT_REGISTER_BYTES, KEPT_REGISTERS_BYTES};
use serde_json::{Map, Value, json};
use text::LineCol;

use crate::editor::Editor;
use crate::environment::{Environment, paths};
use crate::model::buffer::{Buffer, BufferId};
use crate::model::buffers::Buffers;
use crate::model::doc::Doc;
use crate::model::kill_ring::Kill;
use crate::model::marks::Marker;
use crate::model::view::{Shape, View};
use crate::outside::memory::Place;
use crate::outside::session::kept_path;
use crate::window::layout::{Layout, WindowId};
use crate::window::windows::{Configuration, Windows};

const REGISTERS: &str = "registers";

#[derive(Clone, Debug)]
pub(crate) enum Register {
    Text(Kill),
    /// 開いているバッファの中。
    Open {
        buffer: BufferId,
        at: Marker,
        on_disk: OnDisk,
    },
    /// 閉じたファイルの中。
    Closed(Place),
    Windows(Arrangement),
}

/// 画面の分け方と、ペインごとに見ていた所。
#[derive(Clone, Debug)]
pub(crate) struct Arrangement {
    layout: Layout,
    target: WindowId,
    panes: Vec<(WindowId, Pane)>,
}

#[derive(Clone, Debug)]
enum Pane {
    Open(Box<View>, OnDisk),
    Closed(Place),
    /// ファイルの無かったもの。
    Blank,
}

/// ファイルの中での所。覚えた後の編集は捨てるかもしれないので、保存するまで数に入れない。
///
/// 書いている間にも打っていれば、次にすべてを保存したときに進む。
#[derive(Clone, Copy, Debug)]
pub(crate) struct OnDisk {
    at: LineCol,
    /// どの変更まで見たか。
    seen: u64,
}

impl OnDisk {
    fn new(buffer: &Buffer, at: usize) -> Self {
        Self { at: buffer.text().line_col(at), seen: buffer.log().seq() }
    }

    /// 今は、本文の `at` にある。
    fn catch_up(&mut self, buffer: &Buffer, at: usize) {
        if self.seen != buffer.log().seq() && !buffer.is_modified() {
            *self = Self::new(buffer, at);
        }
    }

    /// 書き残す所。ファイルが無ければ、残せない。
    fn place(mut self, buffer: &Buffer, at: usize) -> Option<Place> {
        self.catch_up(buffer, at);
        Some(Place { path: kept_path(buffer)?, at: self.at })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Registers {
    all: BTreeMap<char, Register>,
    /// 大きいので、次に起動したときは残らないもの。
    passing: BTreeSet<char>,
    /// 中身が変わるたびに増える。
    version: u64,
    /// 書き残した位置と分け方。
    written: Map<String, Value>,
    /// まだ書き残していないものがある。
    is_stale: bool,
}

impl Registers {
    pub fn get(&self, name: char) -> Option<&Register> {
        self.all.get(&name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (char, &Register)> {
        self.all.iter().map(|(name, register)| (*name, register))
    }

    /// 覚える。次に起動したときに残らないなら、そのわけを返す。
    fn insert(&mut self, name: char, register: Register) -> Option<&'static str> {
        let size = register.size();
        self.all.insert(name, register);
        self.version += 1;
        let kept = self.all.iter().filter(|(n, _)| **n != name && !self.passing.contains(n));
        let limit = match kept.map(|(_, register)| register.size()).sum::<usize>() {
            _ if size > KEPT_REGISTER_BYTES => Some("too large to keep after quitting"),
            others if others + size > KEPT_REGISTERS_BYTES => Some("no room to keep it after quitting"),
            _ => None,
        };
        if limit.is_some() {
            self.passing.insert(name)
        } else {
            self.passing.remove(&name)
        };
        limit
    }

    /// バッファの名前が変わった。
    pub fn renamed(&mut self) {
        self.version += 1;
    }

    /// 一覧に見えるものが変わると変わる。位置は、本文の編集でずれる。
    pub fn stamp(&self, buffers: &Buffers) -> Vec<u64> {
        let edited = self.all.values().filter_map(|r| match r {
            Register::Open { buffer, .. } => Some(buffers.get(*buffer)?.log().seq()),
            _ => None,
        });
        std::iter::once(self.version).chain(edited).collect()
    }

    /// 編集に追い付かせる。画面の分け方を戻すときまで放っておくと、編集の記録が先に捨てられる。
    pub fn catch_up(&mut self, buffers: &Buffers) {
        for register in self.all.values_mut() {
            if let Register::Open { buffer, at, on_disk } = register {
                buffers.get(*buffer).into_iter().for_each(|b| on_disk.catch_up(b, at.at()));
            }
        }
        for pane in self.panes() {
            if let Pane::Open(view, on_disk) = pane
                && let Some(buffer) = buffers.get(view.buffer)
            {
                view.catch_up(buffer);
                on_disk.catch_up(buffer, view.cursor());
            }
        }
    }

    /// 覚えた分け方の、どれかのペイン。
    fn panes(&mut self) -> impl Iterator<Item = &mut Pane> {
        let windows = self.all.values_mut().filter_map(|r| match r {
            Register::Windows(arrangement) => Some(arrangement),
            _ => None,
        });
        windows.flat_map(|a| &mut a.panes).map(|(_, pane)| pane)
    }

    /// 消えるバッファの中の位置を、ファイルの中の位置にする。ファイルが無ければ忘れる。
    pub fn close(&mut self, id: BufferId, buffer: &Buffer) {
        self.version += 1;
        self.all.retain(|_, register| {
            if let Register::Open { buffer: inside, at, on_disk } = register
                && *inside == id
            {
                let Some(place) = on_disk.place(buffer, at.at()) else { return false };
                *register = Register::Closed(place);
            }
            true
        });
        for pane in self.panes() {
            if let Pane::Open(view, on_disk) = pane
                && view.buffer == id
            {
                view.catch_up(buffer);
                *pane = on_disk.place(buffer, view.cursor()).map_or(Pane::Blank, Pane::Closed);
            }
        }
    }

    /// 開いたファイルの中の位置を、本文に付いて動くようにする。その所が無ければ、覚えた所を残す。
    pub fn open(&mut self, id: BufferId, buffer: &mut Buffer, env: &Environment) {
        let Some(path) = buffer.path.clone() else { return };
        let is_here = |buffer: &Buffer, place: &Place| {
            let text = buffer.text();
            paths::same_file(Path::new(&place.path), &path, env)
                && text.line_col(text.offset_of(place.at)) == place.at
        };
        for register in self.all.values_mut() {
            if let Register::Closed(place) = register
                && is_here(buffer, place)
            {
                let at = buffer.text().offset_of(place.at);
                let on_disk = OnDisk::new(buffer, at);
                *register = Register::Open { buffer: id, at: buffer.marker(at), on_disk };
                self.version += 1;
            }
        }
        for pane in self.panes() {
            if let Pane::Closed(place) = pane
                && is_here(buffer, place)
            {
                *pane = Pane::open(View::starting(id, buffer, place.at), buffer);
            }
        }
    }

    /// 位置と分け方の、書き残す形。
    fn places(&self, buffers: &Buffers) -> Map<String, Value> {
        let value = |register: &Register| match register {
            Register::Text(_) => None,
            Register::Open { buffer, at, on_disk } => {
                Some(Value::Object(on_disk.place(buffers.get(*buffer)?, at.at())?.write()))
            }
            Register::Closed(place) => Some(Value::Object(place.write())),
            Register::Windows(arrangement) => Some(arrangement.write(buffers)),
        };
        self.iter().filter_map(|(name, register)| Some((name.to_string(), value(register)?))).collect()
    }

    fn texts(&self) -> impl Iterator<Item = (String, Value)> {
        self.iter().filter(|(name, _)| !self.passing.contains(name)).filter_map(|(name, register)| {
            let Register::Text(kill) = register else { return None };
            let mut value = json!({ "text": kill.text });
            if kill.shape == Shape::Rectangle {
                value["rectangle"] = json!(true);
            }
            Some((name.to_string(), value))
        })
    }
}

impl Pane {
    fn open(view: View, buffer: &Buffer) -> Self {
        let on_disk = OnDisk::new(buffer, view.cursor());
        Self::Open(Box::new(view), on_disk)
    }
}

impl Register {
    /// 覚えている文字の量。
    fn size(&self) -> usize {
        if let Self::Text(kill) = self { kill.text.len() } else { 0 }
    }

    fn read(value: &Value, windows: &mut Windows) -> Option<Self> {
        if let Some(text) = value.get("text") {
            let is_rectangle = value.get("rectangle").and_then(Value::as_bool) == Some(true);
            let shape = if is_rectangle { Shape::Rectangle } else { Shape::Text };
            return Some(Self::Text(Kill { shape, ..text.as_str()?.into() }));
        }
        let Some(layout) = value.get("layout") else { return Some(Self::Closed(Place::read(value)?)) };
        let mut panes = Vec::new();
        let layout = Layout::read(layout, &mut |pane| {
            // 番号は書き残していない。今のペインと重ならないものを振る
            let id = windows.new_id();
            pane.as_object()?;
            panes.push((id, Place::read(pane).map_or(Pane::Blank, Pane::Closed)));
            Some(id)
        })?;
        let focus = value.get("focus").and_then(Value::as_u64).unwrap_or(0) as usize;
        let target = panes.get(focus).or(panes.first())?.0;
        Some(Self::Windows(Arrangement { layout, target, panes }))
    }
}

impl Arrangement {
    /// ペインに見せているものの名前。
    pub fn names<'a>(&'a self, buffers: &'a Buffers) -> impl Iterator<Item = String> + use<'a> {
        self.panes.iter().map(|(_, pane)| match pane {
            Pane::Open(view, _) => buffers.get(view.buffer).map(|b| b.name.clone()).unwrap_or_default(),
            Pane::Closed(place) => place.name(),
            Pane::Blank => "*scratch*".into(),
        })
    }

    fn write(&self, buffers: &Buffers) -> Value {
        let place = |pane: &Pane| match pane {
            Pane::Open(view, on_disk) => on_disk.place(buffers.get(view.buffer)?, view.cursor()),
            Pane::Closed(place) => Some(place.clone()),
            Pane::Blank => None,
        };
        let layout = self.layout.write(&|id| {
            let pane = self.panes.iter().find(|(window, _)| *window == id);
            pane.and_then(|(_, pane)| place(pane)).map(|p| p.write()).unwrap_or_default()
        });
        let focus = self.panes.iter().position(|(window, _)| *window == self.target);
        json!({ "layout": layout, "focus": focus })
    }
}

impl Editor {
    pub(crate) fn restore_registers(&mut self, state: &Map<String, Value>) {
        let saved = state.get(REGISTERS).and_then(Value::as_object).into_iter().flatten();
        (self.registers.all, self.registers.passing) = Default::default();
        for (name, value) in saved {
            let mut name = name.chars();
            // 改行などの名前は、打てないうえに、一覧の行を崩す
            if let (Some(name), None) = (name.next().filter(|c| !c.is_control()), name.next())
                && let Some(register) = Register::read(value, &mut self.windows)
            {
                let _ = self.registers.insert(name, register);
            }
        }
        self.registers.version += 1;
        self.registers.written = self.registers.places(&self.buffers);
    }

    /// 覚える。次に起動したときに残らないなら、そのわけを返す。
    pub(crate) fn store_register(&mut self, name: char, register: Register) -> Option<&'static str> {
        let limit = self.registers.insert(name, register);
        self.registers.is_stale = true;
        // マクロは何度も繰り返すので、そのたびには書かない
        if !self.keyboard.is_running_macro() {
            self.note_registers();
        }
        limit
    }

    /// 前に書いたものと違っていれば、書き残す。
    pub(crate) fn note_registers(&mut self) {
        let places = self.registers.places(&self.buffers);
        if !self.registers.is_stale && places == self.registers.written {
            return;
        }
        let all: Map<_, _> = places.clone().into_iter().chain(self.registers.texts()).collect();
        (self.registers.written, self.registers.is_stale) = (places, false);
        self.remember_state(REGISTERS, Value::Object(all));
    }

    /// 今のカーソルの位置。
    pub(crate) fn position(&mut self) -> Register {
        let Doc { buffer, view } = self.doc();
        let on_disk = OnDisk::new(buffer, view.cursor);
        Register::Open { buffer: view.buffer, at: buffer.marker(view.cursor), on_disk }
    }

    /// 今の画面の分け方。
    pub(crate) fn arrangement(&self) -> Arrangement {
        let Configuration { layout, target, shown } = self.windows.configuration();
        let pane = |view: View| {
            let buffer = &self.buffers[view.buffer];
            let Some(path) = kept_path(buffer).filter(|_| buffer.is_unread) else {
                return Pane::open(view, buffer);
            };
            // 読み終わるまでは、本文が空
            let at = view.landing.or_else(|| self.place_in(Path::new(&path))).unwrap_or_default();
            Pane::Closed(Place { path, at })
        };
        let panes = shown.into_iter().map(|(window, view)| (window, pane(view))).collect();
        Arrangement { layout, target, panes }
    }

    /// 覚えた分け方に戻す。閉じたファイルは開き直す。
    pub(crate) fn arrange(&mut self, arrangement: Arrangement) {
        // 今のペインは、どれも無くなるかもしれない
        self.remember_points();
        let Arrangement { layout, target, panes } = arrangement;
        let view = |(window, pane): (WindowId, Pane)| match pane {
            Pane::Open(view, _) => (window, *view),
            Pane::Closed(place) => {
                let path = Path::new(&place.path);
                let id = self.buffer_visiting(path).unwrap_or_else(|| self.add_unread(path));
                (window, View::starting(id, &self.buffers[id], place.at))
            }
            Pane::Blank => {
                let id = self.scratch();
                let buffer = &self.buffers[id];
                (window, View::starting(id, buffer, buffer.text().line_col(buffer.last_point)))
            }
        };
        let shown = panes.into_iter().map(view).collect();
        self.restore_windows(Configuration { layout, target, shown });
        self.buffers.touch(self.windows.target_view().buffer);
        self.read_shown();
    }
}
