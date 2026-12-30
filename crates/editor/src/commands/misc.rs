use constants::editing::{FONT_SIZE_MAX, FONT_SIZE_MIN};
use constants::ui::WINDOW_TITLE;
use settings::Setting;

use crate::command::{
    Accepts, ArgSpec, CommandResult, CommandSpec, Context, NOTHING, Picker, Source, Traits,
};
use crate::commands::prompt;
use crate::commands::{INTERNAL, NONE, TEXT, TRANSPARENT};
use crate::event::Effect;
use crate::input::argument::Argument;
use crate::input::keymap::Layer;
use crate::model::language::Language;

const COMMAND: &[ArgSpec] = &[ArgSpec::new(prompt::COMMAND, |_| "M-x ".into()).latin().about(|ask, name| {
    let e = ask.editor;
    let doc = e.catalog.get(name).map(|spec| e.catalog.doc(spec).to_owned()).unwrap_or_default();
    let keys = e.keyboard.keymaps.layer(Layer::GLOBAL).keys_of(name);
    [doc, keys.into_iter().next().unwrap_or_default()]
})];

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
        Err(if c.editor.quit_awaited() { "Canceled" } else { "Quit" }.into())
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
    CommandSpec::new("toggle-input-method", "Toggle Japanese input", TRANSPARENT.union(Traits::ASIDE), |c| {
        c.editor.effects.push(Effect::ToggleInputMethod);
        Ok(())
    }),
    CommandSpec::new("next-tab", "Show the next file in the order of the tabs", TEXT, |c| tab(c, 1)),
    CommandSpec::new("previous-tab", "Show the previous file in the order of the tabs", TEXT, |c| tab(c, -1)),
    CommandSpec::new("text-scale-increase", "Make the text larger", NONE, |c| scale(c, 1)),
    CommandSpec::new("text-scale-decrease", "Make the text smaller", NONE, |c| scale(c, -1)),
    CommandSpec::new("set-highlight-mode", "Set the mode of this buffer", TEXT, |c| {
        let language = Language::all().iter().find(|l| l.name == c.arg(0)).ok_or("[No match]")?;
        c.doc().buffer.set_language(language);
        c.echo(format!("Mode: {}", language.name));
        Ok(())
    })
    .args(&[ArgSpec::new(MODE, |_| "Mode: ".into())]),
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

const MODE: Source = Source::Pick(&Picker {
    history: "",
    candidates: |_, typed| prompt::matching(Language::all().iter().map(|l| l.name), typed),
    accepts: Accepts::One,
    select: NOTHING,
});

fn tab(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let steps = c.count() * direction;
    let tabs = c.editor.buffers.tabs();
    let at = tabs.iter().position(|b| *b == c.editor.view().buffer).unwrap_or(0) as i64;
    let next = tabs[(at + steps).rem_euclid(tabs.len() as i64) as usize];
    c.editor.show_buffer(next);
    Ok(())
}

fn scale(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let setting = Setting::find("fontSize").ok_or("No such setting")?;
    let size = c.editor.settings().font_size as i64 + c.count() * direction;
    let size = size.clamp(FONT_SIZE_MIN as i64, FONT_SIZE_MAX as i64);
    c.editor.change_setting(setting, size.into());
    c.echo(format!("{} set to {size}", setting.label));
    Ok(())
}
