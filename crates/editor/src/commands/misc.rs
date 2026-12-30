use super::{NONE, TRANSPARENT};
use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::dispatch::Argument;
use crate::event::Effect;
use crate::keymap::Layer;
use crate::options::Options;

const COMMAND: &[ArgSpec] = &[ArgSpec::new(Source::Command, |_, _| "M-x ".into())];

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("execute-extended-command", "Run a command by name", TRANSPARENT, |c| {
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
    CommandSpec::new("toggle-input-method", "Toggle Japanese input", TRANSPARENT, |c| {
        c.editor.effects.push(Effect::ToggleInputMethod);
        Ok(())
    }),
    CommandSpec::new("line-number-mode", "Toggle line numbers", NONE, |c| {
        toggle(c, "line-number-mode", "lineNumberMode", |o| &mut o.line_numbers)
    }),
    CommandSpec::new("hl-line-mode", "Toggle highlighting of the current line", NONE, |c| {
        toggle(c, "hl-line-mode", "hlLineMode", |o| &mut o.highlight_line)
    }),
    CommandSpec::new("show-paren-mode", "Toggle highlighting of matching brackets", NONE, |c| {
        toggle(c, "show-paren-mode", "showParenMode", |o| &mut o.show_paren)
    }),
    CommandSpec::new("electric-pair-mode", "Toggle inserting closing brackets", NONE, |c| {
        toggle(c, "electric-pair-mode", "electricPairMode", |o| &mut o.electric_pair)
    }),
    CommandSpec::new("electric-indent-mode", "Toggle indenting new lines", NONE, |c| {
        toggle(c, "electric-indent-mode", "electricIndentMode", |o| &mut o.electric_indent)
    }),
];

/// 設定を切り替え、次回も使うように書き残す。
fn toggle(
    c: &mut Context<'_>,
    mode: &str,
    key: &'static str,
    field: fn(&mut Options) -> &mut bool,
) -> CommandResult {
    let value = field(&mut c.editor.options);
    *value = !*value;
    let value = *value;
    c.editor.effects.push(Effect::Remember { key, value });
    c.echo(format!("{mode} {}", if value { "enabled" } else { "disabled" }));
    Ok(())
}
