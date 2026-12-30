//! 外のプログラムを動かし、答えを本文かバッファに出す。

pub(super) mod agents;
pub(super) mod interactive;
pub(super) mod once;

use crate::command::CommandSpec;

pub(super) const COMMANDS: &[&[CommandSpec]] = &[agents::COMMANDS, interactive::COMMANDS, once::COMMANDS];
