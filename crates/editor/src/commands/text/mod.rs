//! 文字と行の編集。

pub(super) mod completion;
pub(super) mod edit;
pub(super) mod fill;
pub(super) mod indent;
pub(super) mod kill;
pub(super) mod lines;
pub(super) mod mark;
pub(super) mod motion;
mod playback;
pub(super) mod rectangle;
pub(super) mod register;
pub(super) mod typing;

use crate::command::CommandSpec;

pub(super) const COMMANDS: &[&[CommandSpec]] = &[
    completion::COMMANDS,
    edit::COMMANDS,
    fill::COMMANDS,
    indent::COMMANDS,
    kill::COMMANDS,
    lines::COMMANDS,
    mark::COMMANDS,
    motion::COMMANDS,
    playback::COMMANDS,
    rectangle::COMMANDS,
    register::COMMANDS,
];
