//! 一覧とサイドバー。

pub(super) mod apropos;
pub(super) mod bookmark;
pub(super) mod buffer_menu;
pub(super) mod listing;
pub(super) mod panel;

use crate::command::CommandSpec;

pub(super) const COMMANDS: &[&[CommandSpec]] =
    &[apropos::COMMANDS, bookmark::COMMANDS, buffer_menu::COMMANDS, listing::COMMANDS, panel::COMMANDS];
