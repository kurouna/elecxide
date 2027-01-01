//! 編集の履歴の再生を始める。進めることと終えることは `input::playback`。

use std::time::Duration;

use constants::editing::{PLAYBACK, PLAYBACK_MAX_MILLIS};

use crate::command::{CommandSpec, Prefix};
use crate::commands::TEXT;

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[CommandSpec::new(
    "playback-history",
    "Replay the edits of this buffer; C-u <n> sets the ms per edit",
    TEXT,
    |c| {
        let [normal, fast, fastest] = PLAYBACK;
        let every = match c.prefix {
            None => normal,
            Some(Prefix::Universal(n)) if n <= 4 => fast,
            Some(Prefix::Universal(_)) => fastest,
            Some(Prefix::Number(n)) => Duration::from_millis(n.clamp(1, PLAYBACK_MAX_MILLIS) as u64),
        };
        if c.editor.start_playback(every) { Ok(()) } else { Err("No edits to play back".into()) }
    },
)];
