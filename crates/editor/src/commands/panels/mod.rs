//! サイドバー。`panel` が出し入れと行の扱いを受け持ち、残りのファイルが中身を作る。

pub(super) mod files;
pub(super) mod git_actions;
pub(super) mod git_panel;
pub(super) mod outline;
pub(super) mod panel;
pub(super) mod settings_panel;
pub(super) mod undo;

use crate::command::CommandSpec;

pub(super) const COMMANDS: &[&[CommandSpec]] = &[
    files::COMMANDS,
    git_actions::COMMANDS,
    git_panel::COMMANDS,
    outline::COMMANDS,
    panel::COMMANDS,
    settings_panel::COMMANDS,
    undo::COMMANDS,
];
