//! キーボードマクロ。編集の結果でなく打鍵を記録するので、検索やバッファの切り替えも再生できる。

use constants::editing::MAX_REPEAT_BYTES;

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::NONE;
use crate::input::dispatch::Step;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("start-kbd-macro", "Start recording a keyboard macro", NONE, |c| {
        if c.editor.keyboard.macros.is_recording() {
            return Err("Already defining a keyboard macro".into());
        }
        c.editor.keyboard.macros.start();
        c.echo("Defining a keyboard macro...");
        Ok(())
    }),
    CommandSpec::new("end-kbd-macro", "Stop recording the keyboard macro", NONE, |c| {
        c.editor.keyboard.macros.finish()?;
        c.echo("Keyboard macro defined");
        Ok(())
    }),
    CommandSpec::new("call-last-kbd-macro", "Run the last keyboard macro", NONE, call),
];

fn call(c: &mut Context<'_>) -> CommandResult {
    if c.editor.keyboard.macros.is_recording() {
        return Err("Cannot run a macro while defining one".into());
    }
    if c.editor.keyboard.steps.iter().any(|s| matches!(s, Step::MacroEnd { .. })) {
        return Err("A keyboard macro cannot run itself".into());
    }
    if c.editor.keyboard.macros.last().is_empty() {
        return Err("No keyboard macro has been defined".into());
    }
    let buffer = c.editor.view().buffer;
    let first = c.doc().buffer.history.next_id();
    // 先に積んである仕事より前に再生する
    c.editor.keyboard.steps.push_front(Step::MacroEnd { buffer, first });
    let limit = c.editor.buffers.total_bytes() + MAX_REPEAT_BYTES;
    c.editor.keyboard.steps.push_front(Step::Macro { times: c.count(), limit });
    Ok(())
}
