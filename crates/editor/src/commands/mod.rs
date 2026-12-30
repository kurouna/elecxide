//! コマンド。分野ごとのモジュールが表 `COMMANDS` を持ち、`Catalog` が束ねる。

mod dabbrev;
mod edit;
mod file;
mod kill;
mod lines;
mod macros;
mod mark;
mod minibuffer;
mod misc;
mod motion;
mod prompt;
mod register;
mod replace;
mod search;
mod typing;
mod window;

use std::collections::BTreeMap;

use crate::command::{CommandSpec, Traits};
use crate::input::key::{Chord, Key};

pub(crate) use dabbrev::Dabbrev;
pub(crate) use kill::Yank;
pub(crate) use register::Register;
pub(crate) use typing::SELF_INSERT;

pub(crate) const READ_ONLY: &str = "Buffer is read-only";
const NO_REGION: &str = "The mark is not set now, or the region is empty.";

/// 途中の操作をやめるキー。開いている途中やキー列の途中など、割り当てを引けない所でも効く。
pub(crate) const QUIT_KEY: Chord = Chord { ctrl: true, ..Chord::plain(Key::Char('g')) };

const NONE: Traits = Traits::empty();
const FIELD: Traits = Traits::FIELD;
const EDITS: Traits = Traits::EDITS;
const EDITS_FIELD: Traits = EDITS.union(FIELD);
const KILLS: Traits = EDITS_FIELD.union(Traits::KILLS);
const VERTICAL: Traits = Traits::VERTICAL;
const TRANSPARENT: Traits = Traits::TRANSPARENT;
const WINDOWS: Traits = Traits::WINDOWS;

const BUILT_IN: &[&[CommandSpec]] = &[
    motion::COMMANDS,
    edit::COMMANDS,
    lines::COMMANDS,
    dabbrev::COMMANDS,
    kill::COMMANDS,
    mark::COMMANDS,
    register::COMMANDS,
    search::COMMANDS,
    replace::COMMANDS,
    file::COMMANDS,
    window::COMMANDS,
    macros::COMMANDS,
    minibuffer::COMMANDS,
    misc::COMMANDS,
];

/// 名前からコマンドを引く表。拡張のコマンドも同じ表に入る。
#[derive(Debug)]
pub struct Catalog {
    commands: BTreeMap<&'static str, &'static CommandSpec>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self { commands: BUILT_IN.iter().copied().flatten().map(|c| (c.name, c)).collect() }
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

    pub(crate) fn names(&self) -> impl Iterator<Item = &'static str> + Clone {
        self.commands.keys().copied().filter(|n| !INTERNAL.contains(n))
    }
}

/// キーや問い合わせからだけ使い、`M-x` の候補には出さないもの。
const INTERNAL: &[&str] = &[
    "execute-extended-command",
    "overwrite-changed-file",
    "minibuffer-accept",
    "minibuffer-complete",
    "minibuffer-abort",
    "minibuffer-next-candidate",
    "minibuffer-previous-candidate",
    "minibuffer-older",
    "minibuffer-newer",
    "isearch-exit",
    "isearch-abort",
    "isearch-delete-char",
    "isearch-repeat-forward",
    "isearch-repeat-backward",
    "isearch-yank-word",
    "isearch-yank-kill",
    "query-replace-yes",
    "query-replace-no",
    "query-replace-all",
    "query-replace-last",
    "query-replace-quit",
];
