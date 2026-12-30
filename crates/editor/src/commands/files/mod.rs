//! ファイルとプロジェクト。

pub(super) mod file;
pub(super) mod project;

use crate::command::CommandSpec;

pub(super) const COMMANDS: &[&[CommandSpec]] = &[file::COMMANDS, project::COMMANDS];
