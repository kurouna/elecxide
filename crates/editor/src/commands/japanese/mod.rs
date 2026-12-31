//! 日本語入力のコマンド。変換そのものは、外の変換エンジンが行う。

pub(in crate::commands) mod lexicon;

use crate::command::{CommandSpec, Traits};
use crate::commands::{EDITS, EDITS_FIELD, INTERNAL, TRANSPARENT};
use crate::event::Effect;

pub(super) const COMMANDS: &[&[CommandSpec]] = &[lexicon::COMMANDS, INPUT];

const INPUT: &[CommandSpec] = &[
    CommandSpec::new("toggle-input-method", "Toggle Japanese input", TRANSPARENT.union(Traits::ASIDE), |c| {
        c.editor.effects.push(Effect::ToggleInputMethod);
        Ok(())
    }),
    CommandSpec::new("mozc-restart", "Restart the Japanese input after it failed", TRANSPARENT, |c| {
        c.editor.effects.push(Effect::RestartInputMethod);
        c.editor.forget_candidates();
        Ok(())
    }),
    CommandSpec::new("mozc-reconvert", "Convert the region to other Japanese again", EDITS, |c| {
        c.editor.reconvert()
    }),
    // 「変換」のキー。選んでいなければ、日本語入力を切り替える
    CommandSpec::new("convert-key", "Convert the region again, or toggle Japanese input", INTERNAL, |c| {
        let name = if c.doc().selection().is_some() { "mozc-reconvert" } else { "toggle-input-method" };
        c.editor.run_named(name, Vec::new(), c.host);
        Ok(())
    }),
    CommandSpec::new(
        "mozc-undo-commit",
        "Take back the text just converted, or kill to the start of the word",
        TRANSPARENT.union(EDITS_FIELD),
        |c| {
            if c.prefix.is_some() || !c.editor.undo_commit()? {
                let spec = c.editor.catalog.get("backward-kill-word").ok_or("Unknown command")?;
                c.editor.run(spec, c.prefix, Vec::new(), c.host);
            }
            Ok(())
        },
    ),
];
