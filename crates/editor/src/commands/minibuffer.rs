use crate::command::{CommandResult, CommandSpec, Context, Source, Traits};
use crate::commands::FIELD;
use crate::environment::paths;

const PROMPT: Traits = FIELD.union(Traits::INTERNAL);

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("minibuffer-accept", "Confirm the input", PROMPT, |c| {
        c.editor.accept(c.host);
        Ok(())
    }),
    CommandSpec::new("minibuffer-complete", "Complete the input", PROMPT, complete),
    CommandSpec::new("minibuffer-abort", "Cancel the prompt", PROMPT, |c| {
        if let Some(asked) = c.editor.close_minibuffer() {
            (asked.command.aborted)(c.editor);
        }
        c.editor.files.cancel_quit();
        Err("Quit".into())
    }),
    CommandSpec::new("minibuffer-next-candidate", "Select the next candidate", PROMPT, |c| select(c, 1)),
    CommandSpec::new("minibuffer-previous-candidate", "Select the previous candidate", PROMPT, |c| {
        select(c, -1)
    }),
    CommandSpec::new("minibuffer-next-page", "Show the next page of candidates", PROMPT, |c| page(c, 1)),
    CommandSpec::new("minibuffer-previous-page", "Show the previous page of candidates", PROMPT, |c| {
        page(c, -1)
    }),
    CommandSpec::new("minibuffer-older", "Use an earlier input", PROMPT, |c| c.editor.recall(true)),
    CommandSpec::new("minibuffer-newer", "Use a later input", PROMPT, |c| c.editor.recall(false)),
];

fn select(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let steps = c.count() * direction;
    if let Some(mb) = c.editor.mode.prompt_mut() {
        mb.select(steps);
    }
    Ok(())
}

fn page(c: &mut Context<'_>, direction: i64) -> CommandResult {
    if let Some(mb) = c.editor.mode.prompt_mut() {
        mb.turn(direction);
    }
    Ok(())
}

fn complete(c: &mut Context<'_>) -> CommandResult {
    if let Some(mb) = c.editor.mode.prompt_mut() {
        let input = mb.input();
        let (keep, typed) = if matches!(mb.spec().source, Source::File) {
            paths::split_name(&input)
        } else {
            ("", input.as_str())
        };
        mb.complete(keep, typed);
    }
    Ok(())
}
