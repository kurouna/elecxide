//! 打っている途中の状態。

use std::collections::VecDeque;

use crate::command::{CommandSpec, Prefix};
use crate::event::{Input, Preedit};
use crate::input::argument::Argument;
use crate::input::dispatch::Step;
use crate::input::key::Chord;
use crate::input::keymap::Keymaps;
use crate::input::macros::Macros;
use crate::input::mouse::Grab;

#[derive(Debug, Default)]
pub(crate) struct Keyboard {
    pub keymaps: Keymaps,
    /// キー列の途中。
    pub pending: Vec<Chord>,
    pub argument: Option<Argument>,
    /// `C-q` の後。次の文字をそのまま入れる回数。
    pub quoting: Option<i64>,
    pub preedit: Preedit,
    pub overwrite: bool,
    pub last_command: Option<&'static CommandSpec>,
    pub grab: Option<Grab>,
    pub macros: Macros,
    /// これから行う仕事。
    pub steps: VecDeque<Step>,
}

impl Keyboard {
    /// コマンドに渡す前置引数。渡したら消える。
    pub fn take_prefix(&mut self) -> Option<Prefix> {
        self.argument.take().map(|a| a.prefix())
    }

    /// ファイルを待つ間に打たれ、まだ流していない入力。
    pub fn take_typed_ahead(&mut self) -> Vec<Input> {
        let mut typed = Vec::new();
        while let Some(Step::Typed(input)) = self.steps.pop_front_if(|s| matches!(s, Step::Typed(_))) {
            typed.push(input);
        }
        typed
    }

    pub fn cancel(&mut self) {
        self.pending.clear();
        (self.argument, self.quoting) = (None, None);
    }
}
