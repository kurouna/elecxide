//! コマンド。分野ごとのモジュールが表 `COMMANDS` を持ち、`Catalog` が束ねる。

mod apropos;
mod bookmark;
mod buffer_menu;
mod completion;
mod consult;
mod edit;
mod file;
mod fill;
mod font;
mod grep;
mod indent;
mod jump;
mod kill;
mod lines;
mod listing;
mod macros;
mod mark;
mod minibuffer;
mod misc;
mod motion;
mod occur;
mod panel;
mod project;
mod prompt;
mod rectangle;
mod register;
mod replace;
mod search;
mod settings;
mod typing;
mod window;

use std::collections::BTreeMap;
use std::ops::Range;

use crate::command::{CommandSpec, Traits};
use crate::input::key::{Chord, Key};
use crate::input::keymap::Layer;
use crate::model::buffer::BufferId;

pub(crate) use panel::{LAYER as PANEL_LAYER, WIDTHS as PANEL_WIDTHS};
pub(crate) use typing::SELF_INSERT;

pub(crate) const READ_ONLY: &str = "Buffer is read-only";
pub(crate) const PROTECTED: &str = "Text is read-only";
pub(crate) const NO_REGION: &str = "The mark is not set now, or the region is empty.";

/// 途中の操作をやめるキー。開いている途中やキー列の途中など、割り当てを引けない所でも効く。
pub const QUIT_KEY: Chord = Chord { ctrl: true, ..Chord::plain(Key::Char('g')) };

const NONE: Traits = Traits::empty();
const FIELD: Traits = Traits::FIELD;
const EDITS: Traits = Traits::EDITS;
const EDITS_FIELD: Traits = EDITS.union(FIELD);
const KILLS: Traits = EDITS_FIELD.union(Traits::KILLS);
const VERTICAL: Traits = Traits::VERTICAL;
const TRANSPARENT: Traits = Traits::TRANSPARENT;
const REGION: Traits = Traits::REGION;
const EDITS_REGION: Traits = EDITS.union(REGION);
const INTERNAL: Traits = TRANSPARENT.union(Traits::INTERNAL);
const WINDOWS: Traits = Traits::WINDOWS;
const TEXT: Traits = Traits::TEXT;
const LAYOUT: Traits = WINDOWS.union(TEXT);

const BUILT_IN: &[&[CommandSpec]] = &[
    motion::COMMANDS,
    edit::COMMANDS,
    lines::COMMANDS,
    fill::COMMANDS,
    font::COMMANDS,
    indent::COMMANDS,
    completion::COMMANDS,
    kill::COMMANDS,
    mark::COMMANDS,
    rectangle::COMMANDS,
    register::COMMANDS,
    search::COMMANDS,
    listing::COMMANDS,
    consult::COMMANDS,
    jump::COMMANDS,
    occur::COMMANDS,
    panel::COMMANDS,
    grep::COMMANDS,
    project::COMMANDS,
    apropos::COMMANDS,
    bookmark::COMMANDS,
    buffer_menu::COMMANDS,
    replace::COMMANDS,
    file::COMMANDS,
    window::COMMANDS,
    macros::COMMANDS,
    minibuffer::COMMANDS,
    misc::COMMANDS,
];

/// コマンドどうしの間で覚えておくこと。中身は、それぞれのファイルだけが触る。
#[derive(Debug, Default)]
pub(crate) struct Features {
    dabbrev: Option<completion::Dabbrev>,
    /// `expand-region` で広げる前の範囲。続けて使う間だけ有効。
    expanded: Vec<Range<usize>>,
    grep: grep::Grep,
    /// 前に検索した文字と、正規表現か。
    last_search: (String, bool),
    pub(crate) panels: panel::Panels,
    project: project::Project,
    registers: register::Registers,
    /// `next-error` がたどる一覧。
    results: Option<BufferId>,
    suggestion: Option<completion::Suggestion>,
    yank: Option<kill::Yank>,
}

impl Features {
    /// 消えたバッファについて覚えていたことを捨てる。
    pub fn forget(&mut self, id: BufferId) {
        self.registers.forget(id);
        self.results.take_if(|r| *r == id);
    }
}

/// キーの層のすべて。標準の割り当てと名前が合うかを確かめるのに使う。
pub const LAYERS: &[Layer] = &[
    Layer::GLOBAL,
    Layer::MINIBUFFER,
    Layer::SEARCH,
    Layer::REPLACE,
    Layer::JUMP,
    apropos::LAYER,
    bookmark::LAYER,
    buffer_menu::LAYER,
    completion::LAYER,
    grep::LAYER,
    indent::LAYER,
    occur::LAYER,
    panel::LAYER,
];

/// 名前からコマンドを引く表。拡張のコマンドも同じ表に入る。
#[derive(Debug)]
pub struct Catalog {
    commands: BTreeMap<&'static str, &'static CommandSpec>,
}

impl Default for Catalog {
    fn default() -> Self {
        let mut commands: BTreeMap<_, _> = settings::COMMANDS.iter().map(|c| (c.name, c)).collect();
        commands.extend(BUILT_IN.iter().copied().flatten().map(|c| (c.name, c)));
        Self { commands }
    }
}

impl Catalog {
    pub fn get(&self, name: &str) -> Option<&'static CommandSpec> {
        self.commands.get(name).copied()
    }

    /// 拡張のコマンドを足す。組み込みのコマンドは置き換えられない。
    pub(crate) fn add(&mut self, spec: CommandSpec) -> bool {
        if self.commands.contains_key(spec.name) {
            return false;
        }
        // 拡張は起動時に 1 度だけ読むので、終わりまで持ち続けてよい
        self.commands.insert(spec.name, Box::leak(Box::new(spec)));
        true
    }

    pub fn iter(&self) -> impl Iterator<Item = &'static CommandSpec> {
        self.commands.values().copied()
    }

    /// `M-x` の候補に出す名前。
    pub(crate) fn names(&self) -> impl Iterator<Item = &'static str> + Clone {
        self.commands.values().filter(|c| !c.traits.contains(Traits::INTERNAL)).map(|c| c.name)
    }
}
