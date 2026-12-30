//! 行ごとに行き先のある一覧。

pub(super) mod apropos;
pub(super) mod bookmark;
pub(super) mod buffer_menu;
pub(super) mod listing;

use crate::command::CommandSpec;

pub(super) const COMMANDS: &[&[CommandSpec]] =
    &[apropos::COMMANDS, bookmark::COMMANDS, buffer_menu::COMMANDS, listing::COMMANDS];
