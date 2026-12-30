use super::FIELD;
use crate::command::{CommandResult, CommandSpec, Context, Source};
use crate::paths;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("minibuffer-accept", "Confirm the input", FIELD, |c| {
        c.editor.accept(c.host);
        Ok(())
    }),
    CommandSpec::new("minibuffer-complete", "Complete the input", FIELD, complete),
    CommandSpec::new("minibuffer-abort", "Cancel the prompt", FIELD, |c| {
        c.editor.close_minibuffer();
        c.editor.conflict = None;
        c.editor.quitting = false;
        Err("Quit".into())
    }),
    CommandSpec::new("minibuffer-next-candidate", "Select the next candidate", FIELD, |c| select(c, 1)),
    CommandSpec::new("minibuffer-previous-candidate", "Select the previous candidate", FIELD, |c| {
        select(c, -1)
    }),
    CommandSpec::new("minibuffer-older", "Use an earlier input", FIELD, |c| c.editor.recall(true)),
    CommandSpec::new("minibuffer-newer", "Use a later input", FIELD, |c| c.editor.recall(false)),
];

fn select(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let steps = c.count() * direction;
    if let Some(mb) = &mut c.editor.minibuffer {
        mb.select(steps);
    }
    Ok(())
}

fn complete(c: &mut Context<'_>) -> CommandResult {
    if let Some(mb) = &mut c.editor.minibuffer {
        let input = mb.input();
        let (keep, typed) =
            if mb.spec().source == Source::File { paths::split_name(&input) } else { ("", input.as_str()) };
        mb.complete(keep, typed);
    }
    Ok(())
}
