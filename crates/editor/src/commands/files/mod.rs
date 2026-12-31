//! ファイルとプロジェクト。

pub(super) mod dialog;
pub(super) mod file;
pub(super) mod project;

use crate::command::CommandSpec;

pub(super) const COMMANDS: &[&[CommandSpec]] = &[dialog::COMMANDS, file::COMMANDS, project::COMMANDS];
