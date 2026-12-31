//! 探す、替える、飛ぶ。

pub(super) mod candidates;
pub(super) mod consult;
pub(super) mod grep;
pub(super) mod jump;
pub(super) mod occur;
pub(super) mod replace;
pub(super) mod search;
pub(super) mod sweep;

use crate::command::CommandSpec;

pub(super) const COMMANDS: &[&[CommandSpec]] = &[
    consult::COMMANDS,
    grep::COMMANDS,
    jump::COMMANDS,
    occur::COMMANDS,
    replace::COMMANDS,
    search::COMMANDS,
    sweep::COMMANDS,
];
