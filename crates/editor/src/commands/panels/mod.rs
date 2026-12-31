//! サイドバー。`panel` が出し入れと行の扱いを受け持ち、残りのファイルが中身を作る。

pub(super) mod git;
pub(super) mod outline;
pub(super) mod panel;
pub(super) mod settings_panel;
pub(super) mod tree;
pub(super) mod undo;
pub(super) mod workspace;

use crate::command::CommandSpec;
use crate::commands::agent;
use crate::commands::lists::bookmark;
use crate::commands::text::{kill, register};

pub(super) const COMMANDS: &[&[CommandSpec]] = &[
    tree::COMMANDS,
    git::actions::COMMANDS,
    git::COMMANDS,
    outline::COMMANDS,
    panel::COMMANDS,
    settings_panel::COMMANDS,
    undo::COMMANDS,
    workspace::COMMANDS,
];

/// サイドバーの種類。並びは、起動したときに出す順。
const PANELS: &[&panel::PanelSpec] = &[
    &tree::FILES,
    &git::GIT,
    &bookmark::BOOKMARKS,
    &outline::OUTLINE,
    &undo::HISTORY,
    &settings_panel::SETTINGS,
    &bookmark::RECENT,
    &kill::RING,
    &register::PANEL,
    &agent::PANEL,
];
