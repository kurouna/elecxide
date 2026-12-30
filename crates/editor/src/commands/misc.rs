use constants::ui::WINDOW_TITLE;

use super::{INTERNAL, NONE, TEXT, TRANSPARENT, prompt};
use crate::command::{ArgSpec, CommandSpec};
use crate::event::Effect;
use crate::input::argument::Argument;

const COMMAND: &[ArgSpec] = &[ArgSpec::new(prompt::COMMAND, |_| "M-x ".into())];

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("execute-extended-command", "Run a command by name", INTERNAL, |c| {
        let spec = c.editor.catalog.get(c.arg(0)).ok_or("[No match]")?;
        c.editor.run(spec, c.prefix, Vec::new(), c.host);
        Ok(())
    })
    .args(COMMAND),
    CommandSpec::new("keyboard-quit", "Cancel the current operation", NONE, |c| {
        c.doc().clear_mark();
        c.editor.keyboard.macros.cancel();
        Err("Quit".into())
    }),
    CommandSpec::new("universal-argument", "Give a number to the next command", TRANSPARENT, |c| {
        let argument = Argument::universal(c.prefix);
        c.echo(argument.label());
        c.editor.keyboard.argument = Some(argument);
        Ok(())
    }),
    CommandSpec::new("version", "Show the version", NONE, |c| {
        c.echo(format!("{WINDOW_TITLE} {}", env!("CARGO_PKG_VERSION")));
        Ok(())
    }),
    CommandSpec::new("toggle-input-method", "Toggle Japanese input", TRANSPARENT, |c| {
        c.editor.effects.push(Effect::ToggleInputMethod);
        Ok(())
    }),
    CommandSpec::new("toggle-truncate-lines", "Toggle wrapping of long lines in this buffer", TEXT, |c| {
        let wrapping = c.editor.settings().line_wrapping;
        let buffer = c.doc().buffer;
        let truncate = !buffer.truncate_lines.unwrap_or(!wrapping);
        buffer.truncate_lines = Some(truncate);
        c.echo(format!("Truncate long lines {}", if truncate { "enabled" } else { "disabled" }));
        Ok(())
    }),
    CommandSpec::new("visual-line-mode", "Toggle wrapping between words and moving by rows", TEXT, |c| {
        let buffer = c.doc().buffer;
        buffer.visual_line = !buffer.visual_line;
        let is_on = buffer.visual_line;
        c.echo(format!("Visual line mode {}", if is_on { "enabled" } else { "disabled" }));
        Ok(())
    }),
];
