//! 字下げのコマンド。揃え方は `transform` にある。

use std::ops::Range;

use transform::{reindent, shift};

use crate::command::{CommandResult, CommandSpec, Context, Traits};
use crate::commands::text::lines::selected_lines;
use crate::commands::{EDITS, INTERNAL};
use crate::input::keys::keymap::Layer;
use crate::input::mode::{Mode, Transient};
use crate::model::doc::{Doc, Point};
use crate::model::language::Blocks;
use crate::model::undo::EditKind;

const SHIFTS: Traits = EDITS.union(Traits::INTERNAL);

pub(in crate::commands) const LAYER: Layer = Layer("indent-rigidly");

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("indent-region", "Re-indent the lines in the region by their brackets", EDITS, |c| {
        let lines = lines(&c.doc());
        indent(c, lines).map(|_| ())
    }),
    CommandSpec::new("indent-buffer", "Re-indent the whole buffer by its brackets", EDITS, |c| {
        let lines = 0..c.doc().text().line_count();
        let changed = indent(c, lines)?;
        c.echo(if changed { "Indented buffer" } else { "Buffer is already indented" });
        Ok(())
    }),
    CommandSpec::new("indent-rigidly", "Shift the region right or left", EDITS, rigidly),
    CommandSpec::new("indent-rigidly-left", "Shift left by a column", SHIFTS, |c| shift_by(c, -1)),
    CommandSpec::new("indent-rigidly-right", "Shift right by a column", SHIFTS, |c| shift_by(c, 1)),
    CommandSpec::new("indent-rigidly-left-to-tab-stop", "Shift left by a tab", SHIFTS, |c| {
        let columns = c.editor.settings().tab_width as i64;
        shift_by(c, -columns)
    }),
    CommandSpec::new("indent-rigidly-right-to-tab-stop", "Shift right by a tab", SHIFTS, |c| {
        let columns = c.editor.settings().tab_width as i64;
        shift_by(c, columns)
    }),
    CommandSpec::new("transient-exit", "Leave the keys that are in effect for now", INTERNAL, |c| {
        c.editor.mode = Mode::Edit;
        Ok(())
    }),
];

/// 選択範囲がかかる行か、カーソルのある行。
fn lines(doc: &Doc<'_>) -> Range<usize> {
    let here = doc.text().line_of(doc.cursor());
    selected_lines(doc).unwrap_or(here..here + 1)
}

/// 変わったかどうかを返す。
fn indent(c: &mut Context<'_>, lines: Range<usize>) -> Result<bool, String> {
    let tab_width = c.editor.settings().tab_width;
    let mut doc = c.doc();
    let language = doc.buffer.language;
    if language.blocks != Blocks::Brackets {
        return Err(format!("Indentation is not supported for this mode: {}", language.name));
    }
    let edits = reindent(doc.text(), lines, language.dialect, tab_width);
    doc.edit_selected(&edits, EditKind::Paste, Point::After);
    Ok(!edits.is_empty())
}

/// 前置引数があればその桁だけ、無ければ矢印キーでずらす。
fn rigidly(c: &mut Context<'_>) -> CommandResult {
    // 前にずらした分とは別の undo にする
    c.doc().buffer.history.finish_group();
    if c.prefix.is_some() {
        let columns = c.count();
        return shift_by(c, columns);
    }
    c.editor.mode = Mode::Transient(Transient {
        layers: &[Layer::GLOBAL, LAYER],
        hint: "Indent rigidly: Use <Left> / <Right> to shift. <Enter> to exit.",
    });
    Ok(())
}

fn shift_by(c: &mut Context<'_>, columns: i64) -> CommandResult {
    let tab_width = c.editor.settings().tab_width;
    let mut doc = c.doc();
    let lines = lines(&doc);
    let edits = shift(doc.text(), lines, columns, tab_width);
    doc.edit_selected(&edits, EditKind::Indent, Point::After);
    Ok(())
}
