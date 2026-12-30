use constants::ui::WINDOW_TITLE;

use super::{INTERNAL, NONE, TRANSPARENT, prompt};
use crate::command::{ArgSpec, CommandSpec};
use crate::event::Effect;
use crate::input::dispatch::Argument;
use crate::input::keymap::Layer;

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
        c.editor.macros.recording = None;
        Err("Quit".into())
    }),
    CommandSpec::new("universal-argument", "Give a number to the next command", TRANSPARENT, |c| {
        let argument = Argument::universal(c.prefix);
        c.echo(argument.label());
        c.editor.argument = Some(argument);
        Ok(())
    }),
    CommandSpec::new("where-is", "Show the keys that run a command", NONE, |c| {
        let name = c.arg(0).to_owned();
        let keys = c.editor.keymaps.layer(Layer::Global).keys_of(&name);
        c.echo(if keys.is_empty() {
            format!("{name} is not on any key")
        } else {
            format!("{name} is on {}", keys.join(", "))
        });
        Ok(())
    })
    .args(COMMAND),
    CommandSpec::new("version", "Show the version", NONE, |c| {
        c.echo(format!("{WINDOW_TITLE} {}", env!("CARGO_PKG_VERSION")));
        Ok(())
    }),
    CommandSpec::new("toggle-input-method", "Toggle Japanese input", TRANSPARENT, |c| {
        c.editor.effects.push(Effect::ToggleInputMethod);
        Ok(())
    }),
    CommandSpec::new("toggle-truncate-lines", "Toggle wrapping of long lines in this buffer", NONE, |c| {
        let wrapping = c.editor.options.line_wrapping;
        let buffer = c.doc().buffer;
        let truncate = !buffer.truncate_lines.unwrap_or(!wrapping);
        buffer.truncate_lines = Some(truncate);
        c.echo(format!("Truncate long lines {}", if truncate { "enabled" } else { "disabled" }));
        Ok(())
    }),
    CommandSpec::new("visual-line-mode", "Toggle wrapping between words and moving by rows", NONE, |c| {
        let buffer = c.doc().buffer;
        buffer.visual_line = !buffer.visual_line;
        let is_on = buffer.visual_line;
        c.echo(format!("Visual line mode {}", if is_on { "enabled" } else { "disabled" }));
        Ok(())
    }),
];
