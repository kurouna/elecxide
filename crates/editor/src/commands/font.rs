//! バッファごとの書体。全体の書体と大きさは設定にある。

use settings::{font_names, show_fonts};

use crate::command::{Accepts, ArgSpec, CommandSpec, Context, NOTHING, Picker, Source};
use crate::commands::TEXT;
use crate::commands::prompt::matching;

pub(super) const COMMANDS: &[CommandSpec] = &[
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
