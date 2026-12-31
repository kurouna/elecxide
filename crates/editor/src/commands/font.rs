//! バッファごとの書体と、文字の大きさ。全体の書体は設定にある。

use constants::editing::{FONT_SIZE_MAX, FONT_SIZE_MIN};
use settings::{Setting, font_names, show_fonts};

use crate::command::{Accepts, ArgSpec, CommandResult, CommandSpec, Context, NOTHING, Picker, Source};
use crate::commands::prompt::matching;
use crate::commands::{NONE, TEXT};

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("text-scale-increase", "Make the text larger", NONE, |c| scale(c, 1)),
    CommandSpec::new("text-scale-decrease", "Make the text smaller", NONE, |c| scale(c, -1)),
    CommandSpec::new("set-font", "Set the font of the current buffer only", TEXT, |c| {
        let fonts = font_names(c.arg(0));
        c.echo(match &fonts[..] {
            [] => "Buffer font reset to default".into(),
            fonts => format!("Buffer font set to {}", show_fonts(fonts)),
        });
        c.doc().buffer.fonts = fonts;
        Ok(())
    })
    .args(&[ArgSpec::new(
        Source::Pick(&Picker {
            history: "",
            candidates: |ask, typed| matching(ask.editor.env.fonts.iter().map(String::as_str), typed),
            accepts: Accepts::Anything,
            select: NOTHING,
        }),
        |ask| {
            format!(
                "Buffer font (now {}, empty for default): ",
                shown(&ask.editor.buffer().fonts, ask.editor.settings())
            )
        },
    )]),
    CommandSpec::new("get-font", "Show the font of the current buffer", TEXT, |c: &mut Context<'_>| {
        let fonts = &c.editor.buffer().fonts;
        let from = if fonts.is_empty() { "Default" } else { "Buffer Local" };
        c.echo(format!("Buffer font: {} ({from})", shown(fonts, c.editor.settings())));
        Ok(())
    }),
];

fn shown(fonts: &[String], settings: &settings::Settings) -> String {
    show_fonts(if fonts.is_empty() { &settings.fonts } else { fonts })
}

fn scale(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let setting = Setting::find("fontSize").ok_or("No such setting")?;
    let size = c.editor.settings().font_size as i64 + c.count() * direction;
    let size = size.clamp(FONT_SIZE_MIN as i64, FONT_SIZE_MAX as i64);
    c.editor.change_setting(setting, size.into());
    c.echo(format!("{} set to {size}", setting.label));
    Ok(())
}
