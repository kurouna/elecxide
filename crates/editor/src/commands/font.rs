//! 全体とバッファごとの書体と、文字の大きさ。

use constants::editing::{FONT_SIZE_MAX, FONT_SIZE_MIN};
use settings::{Setting, Settings, font_names, show_fonts};

use crate::command::{Accepts, ArgSpec, CommandResult, CommandSpec, Context, NOTHING, Picker, Source};
use crate::commands::prompt::matching;
use crate::commands::{NONE, TEXT};

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("text-scale-increase", "Make the text larger", NONE, |c| scale(c, 1)),
    CommandSpec::new("text-scale-decrease", "Make the text smaller", NONE, |c| scale(c, -1)),
    CommandSpec::new("set-font", "Set the font of the current buffer only", TEXT, |c| {
        let fonts = font_names(c.arg(0));
        let done = if fonts.is_empty() { "reset" } else { "set" };
        c.echo(format!("Buffer font {done} to {}", shown(&fonts, c.editor.settings())));
        c.doc().buffer.fonts = fonts;
        Ok(())
    })
    .args(&[ArgSpec::new(INSTALLED, |ask| {
        let (own, all) = (&ask.editor.buffer().fonts, &ask.editor.settings().fonts);
        format!(
            "Buffer font (now {}; empty for {}): ",
            brief(if own.is_empty() { all } else { own }),
            brief(all)
        )
    })]),
    CommandSpec::new(
        "set-default-font",
        "Set the fonts of the text, and its size with Font-14",
        NONE,
        set_default,
    )
    .args(&[ArgSpec::new(INSTALLED, |ask| {
        let standard = Settings::default().fonts;
        format!(
            "Default font (now {}; empty for {}): ",
            brief(&ask.editor.settings().fonts),
            brief(&standard)
        )
    })
    .check(|ask, typed| {
        let (_, size) = with_size(&ask.editor.env.fonts, &typed);
        size.map_or(Ok(()), |size| setting("fontSize")?.parse(size).map(|_| ())).map(|()| typed)
    })
    .preview(|e, name| {
        if let Ok((s, value)) = setting("fontFamily").and_then(|s| Ok((s, s.parse(name)?))) {
            e.try_settings(&[(s, value)]);
        }
    })]),
    CommandSpec::new("get-font", "Show the font of the current buffer", TEXT, |c: &mut Context<'_>| {
        let fonts = &c.editor.buffer().fonts;
        let from = if fonts.is_empty() { "Default" } else { "Buffer Local" };
        c.echo(format!("Buffer font: {} ({from})", shown(fonts, c.editor.settings())));
        Ok(())
    }),
];

const INSTALLED: Source = Source::Pick(&Picker {
    history: "",
    candidates: |ask, typed| matching(ask.editor.env.fonts.iter().map(String::as_str), typed),
    accepts: Accepts::Anything,
    select: NOTHING,
});

fn setting(key: &str) -> Result<&'static Setting, String> {
    Setting::find(key).ok_or("No such setting".into())
}

/// `Consolas-14` を書体と大きさに分ける。入っている書体の名前なら、数で終わっていても名前のまま。
fn with_size<'a>(installed: &[String], typed: &'a str) -> (&'a str, Option<&'a str>) {
    let is_size = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match typed.trim().rsplit_once('-') {
        Some((name, size)) if is_size(size) && !installed.iter().any(|f| f == typed.trim()) => {
            (name, Some(size))
        }
        _ => (typed, None),
    }
}

/// 何も打たなければ、標準に戻す。
fn set_default(c: &mut Context<'_>) -> CommandResult {
    let (name, size) = with_size(&c.editor.env.fonts, c.arg(0));
    let (family, scale) = (setting("fontFamily")?, setting("fontSize")?);
    let fonts = family.parse(name)?;
    let done = if fonts == family.standard() { "reset" } else { "set" };
    let mut message = format!("{} {done} to {}", family.label, family.show(&fonts));
    if let Some(size) = size {
        message += &format!(" at size {size}");
        let size = scale.parse(size)?;
        c.editor.change_setting(scale, size);
    }
    c.editor.change_setting(family, fonts);
    c.echo(message);
    Ok(())
}

/// 問いに入る長さ。先頭の書体だけを見せる。
fn brief(fonts: &[String]) -> String {
    show_fonts(&fonts[..fonts.len().min(1)]) + if fonts.len() > 1 { ", …" } else { "" }
}

fn shown(fonts: &[String], settings: &Settings) -> String {
    show_fonts(if fonts.is_empty() { &settings.fonts } else { fonts })
}

fn scale(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let setting = setting("fontSize")?;
    let size = c.editor.settings().font_size as i64 + c.count() * direction;
    let size = size.clamp(FONT_SIZE_MIN as i64, FONT_SIZE_MAX as i64);
    c.editor.change_setting(setting, size.into());
    c.echo(format!("{} set to {size}", setting.label));
    Ok(())
}
