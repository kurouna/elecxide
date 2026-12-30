//! キーボードマクロ。編集の結果でなく打鍵を記録するので、検索やバッファの切り替えも再生できる。

use constants::editing::MAX_REPEAT_BYTES;

use super::NONE;
use crate::command::{CommandResult, CommandSpec, Context};
use crate::input::dispatch::Step;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("start-kbd-macro", "Start recording a keyboard macro", NONE, |c| {
        if c.editor.macros.recording.is_some() {
            return Err("Already defining a keyboard macro".into());
        }
        c.editor.macros.recording = Some(Vec::new());
        c.editor.macros.sequence_start = 0;
        c.echo("Defining a keyboard macro...");
        Ok(())
    }),
    CommandSpec::new("end-kbd-macro", "Stop recording the keyboard macro", NONE, |c| {
        let macros = &mut c.editor.macros;
        let mut recorded = macros.recording.take().ok_or("Not defining a keyboard macro")?;
        recorded.truncate(macros.sequence_start);
        if recorded.is_empty() {
            return Err("Ignoring an empty keyboard macro".into());
        }
        macros.last = recorded;
        c.echo("Keyboard macro defined");
        Ok(())
    }),
    CommandSpec::new("call-last-kbd-macro", "Run the last keyboard macro", NONE, call),
];

fn call(c: &mut Context<'_>) -> CommandResult {
    if c.editor.macros.recording.is_some() {
        return Err("Cannot run a macro while defining one".into());
    }
    if c.editor.steps.iter().any(|s| matches!(s, Step::MacroEnd { .. })) {
        return Err("A keyboard macro cannot run itself".into());
    }
    if c.editor.macros.last.is_empty() {
        return Err("No keyboard macro has been defined".into());
    }
    let buffer = c.editor.view().buffer;
    let first = c.doc().buffer.history.next_id();
    // 先に積んである仕事より前に再生する
    c.editor.steps.push_front(Step::MacroEnd { buffer, first });
    let limit = c.editor.text_bytes() + MAX_REPEAT_BYTES;
    c.editor.steps.push_front(Step::Macro { times: c.count(), limit });
    Ok(())
}
