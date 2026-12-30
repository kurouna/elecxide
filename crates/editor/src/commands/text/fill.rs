//! 段落を折り直すコマンド。折り方は `transform::fill` にある。

use constants::editing::WRAP_COLUMN_MAX;
use settings::Setting;
use text::column_at_byte;
use transform::{Fill, fill, paragraph_around};

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Prefix, Source};
use crate::commands::prompt;
use crate::commands::text::lines::selected_lines;
use crate::commands::{EDITS, NONE};
use crate::model::doc::Point;
use crate::model::undo::EditKind;

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("fill-paragraph", "Re-wrap the paragraph at the wrap column", EDITS, |c| {
        let column = c.editor.settings().wrap_column;
        refill(c, Fill::Column(column))
    }),
    CommandSpec::new("fill-paragraph-semlf", "Re-wrap with one sentence per line", EDITS, |c| {
        let column = c.editor.settings().wrap_column;
        refill(c, Fill::Sentences(column))
    }),
    CommandSpec::new("unfill-paragraph", "Join the paragraph into a single line", EDITS, |c| {
        refill(c, Fill::Join)
    }),
    CommandSpec::new("set-wrap-column", "Set the column at which paragraphs are wrapped", NONE, set_column)
        .args(&[ArgSpec::new(Source::Text("number"), |ask| {
            format!("Wrap column (current: {}): ", ask.editor.settings().wrap_column)
        })
        .check(|_, typed| prompt::number(&typed).and_then(column).map(|n| n.to_string()))
        .needed(|ask| ask.prefix.is_none())]),
];

/// 選択範囲がかかる段落か、カーソルのある段落。
fn refill(c: &mut Context<'_>, how: Fill) -> CommandResult {
    let tab_width = c.editor.settings().tab_width;
    let mut doc = c.doc();
    let text = doc.text();
    let lines = selected_lines(&doc).or_else(|| paragraph_around(text, text.line_of(doc.cursor())));
    let (verb, state) = match how {
        Fill::Join => ("Unfilled", "Already unfilled (single line)".into()),
        Fill::Column(n) => ("Filled", format!("Already filled (wrap-column: {n})")),
        Fill::Sentences(n) => ("Filled", format!("Already filled (semantic linefeeds, wrap-column: {n})")),
    };
    let lines = lines.ok_or("No paragraph to fill")?;
    let edits = fill(text, lines, how, tab_width);
    doc.edit(&edits, EditKind::Paste, Point::After);
    c.echo(if edits.is_empty() { state } else { format!("{verb} paragraph") });
    Ok(())
}

fn column(n: i64) -> Result<usize, String> {
    match usize::try_from(n) {
        Ok(n @ 1..=WRAP_COLUMN_MAX) => Ok(n),
        Ok(1..) => Err(format!("Wrap column must be at most {WRAP_COLUMN_MAX}")),
        _ => Err("Wrap column must be at least 1".into()),
    }
}

/// `C-u` だけなら今の桁にする。
fn set_column(c: &mut Context<'_>) -> CommandResult {
    let tab_width = c.editor.settings().tab_width;
    let n = match c.prefix {
        None => prompt::number(c.arg(0))?,
        Some(Prefix::Number(n)) => n,
        Some(Prefix::Universal(_)) => {
            let doc = c.doc();
            let line = doc.cursor_line();
            column_at_byte(&doc.text().slice(line.clone()), doc.cursor() - line.start, tab_width) as i64
        }
    };
    let column = column(n)?;
    let setting = Setting::find("wrapColumn").ok_or("No such setting")?;
    let previous = c.editor.settings().wrap_column;
    c.editor.change_setting(setting, column.into());
    c.echo(format!("Wrap column set to {column} (was {previous})"));
    Ok(())
}
