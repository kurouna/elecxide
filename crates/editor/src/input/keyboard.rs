//! 打っている途中の状態。

use std::collections::VecDeque;

use crate::command::{CommandSpec, Prefix};
use crate::event::Preedit;
use crate::input::conversion::{Committed, Rewrite};
use crate::input::dispatch::Step;
use crate::input::keys::Chord;
use crate::input::keys::argument::Argument;
use crate::input::keys::keymap::Keymaps;
use crate::input::keys::macros::Macros;
use crate::input::mouse::Grab;
use crate::model::buffer::BufferId;
use crate::window::layout::WindowId;

#[derive(Debug, Default)]
pub(crate) struct Keyboard {
    pub keymaps: Keymaps,
    /// 使う人の入力の数。間に何か打ったかを見分ける。
    pub typed: u64,
    /// まだ届いていない打鍵があるか。
    pub is_held: bool,
    /// キー列の途中。
    pub pending: Vec<Chord>,
    pub argument: Option<Argument>,
    /// `C-q` の後。次の文字をそのまま入れる回数。
    pub quoting: Option<i64>,
    pub preedit: Preedit,
    /// 変換中の文字で置き換える、本文にある文字。
    pub rewrite: Option<Rewrite>,
    /// 確定したばかりの文字。
    pub committed: Option<Committed>,
    pub overwrite: bool,
    /// 前の打鍵が終わったときのペインとバッファ。
    pub place: Option<(WindowId, BufferId)>,
    pub last_command: Option<&'static CommandSpec>,
    pub grab: Option<Grab>,
    pub macros: Macros,
    /// これから行う仕事。
    pub steps: VecDeque<Step>,
}

impl Keyboard {
    pub fn is_running_macro(&self) -> bool {
        self.steps.iter().any(|s| matches!(s, Step::MacroEnd(_)))
    }

    /// コマンドに渡す前置引数。渡したら消える。
    pub fn take_prefix(&mut self) -> Option<Prefix> {
        self.argument.take().map(|a| a.prefix())
    }

    pub fn cancel(&mut self) {
        self.pending.clear();
        (self.argument, self.quoting) = (None, None);
    }
}
