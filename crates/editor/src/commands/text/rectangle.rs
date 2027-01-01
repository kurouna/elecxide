//! 矩形の選択と編集。矩形そのものの計算は `transform::Rectangle` にある。

use transform::Rectangle;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::commands::text::kill;
use crate::commands::{EDITS, EDITS_REGION, NO_REGION, NONE, REGION};
use crate::editor::Editor;
use crate::model::doc::Point;
use crate::model::kill_ring::Kill;
use crate::model::undo::EditKind;
use crate::model::view::{Shape, View};

const TOO_LONG: &str = "The line is too long for a rectangle";

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("rectangle-mark-mode", "Toggle selecting a rectangle", NONE, mark_mode),
    CommandSpec::new("kill-rectangle", "Kill the rectangle between point and mark", EDITS_REGION, kill),
    CommandSpec::new("delete-rectangle", "Delete the rectangle without saving it", EDITS_REGION, delete),
    CommandSpec::new("copy-rectangle-as-kill", "Copy the rectangle between point and mark", REGION, copy),
    CommandSpec::new("yank-rectangle", "Insert the last killed rectangle at point", EDITS, |c| {
        let kill = c.editor.kill_ring.last_rectangle().cloned().ok_or("Rectangle ring is empty")?;
        kill::insert(c, &kill, 1, false).map(|_| ())
    }),
    CommandSpec::new(
        "string-rectangle",
        "Replace each line of the rectangle with a string",
        EDITS_REGION,
        |c| {
            let (with, rectangle) = (c.arg(0).to_owned(), current(c)?);
            let mut doc = c.doc();
            let edits = rectangle.replace(doc.text(), &with)?;
            doc.edit(&edits, EditKind::Paste, Point::After);
            Ok(())
        },
    )
    .args(&[ArgSpec::new(Source::Text("string"), |_| "String rectangle: ".into())]),
];

/// 選択があれば矩形に変える。もう矩形なら選択ごとやめる。
fn mark_mode(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    if doc.view.is_rectangle() {
        doc.clear_mark();
        c.echo("Rectangle Mark mode disabled");
        return Ok(());
    }
    if !doc.view.is_mark_active() {
        doc.set_mark(doc.cursor());
    }
    doc.view.selecting = Some(Shape::Rectangle);
    c.echo("Rectangle Mark mode enabled");
    Ok(())
}

/// カーソルとマークを角とする矩形。普通の選択でもよい。
pub(in crate::commands) fn current(c: &mut Context<'_>) -> Result<Rectangle, String> {
    let tab_width = c.editor.settings().tab_width;
    let doc = c.doc();
    let region = doc.region().ok_or(NO_REGION)?;
    let rectangle = Rectangle::between(doc.text(), region.start, region.end, tab_width);
    rectangle.ok_or(TOO_LONG.into())
}

impl Editor {
    /// `view` で選んでいる文字。矩形なら、その行ごと。選んでいなければ空。
    ///
    /// 見えている選択と同じものだけを、外へ送る。間の文字まで送らない。
    pub(in crate::commands) fn chosen(&self, view: &View) -> Result<String, String> {
        let text = self.buffers[view.buffer].text();
        if !view.is_rectangle() {
            return Ok(view.region(text).map(|r| text.slice(r).into_owned()).unwrap_or_default());
        }
        let rectangle = view.rectangle(text, self.settings().tab_width).ok_or(TOO_LONG)?;
        Ok(rectangle.rows(text)?.join("\n"))
    }
}

/// 続いた 1 つの範囲を入れ替えるコマンドが、間の文字まで変えないように断る。
pub(in crate::commands) fn refuse(view: &View) -> CommandResult {
    if view.is_rectangle() { Err("Not available for a rectangle".into()) } else { Ok(()) }
}

/// 矩形の中身。
pub(in crate::commands) fn contents(c: &mut Context<'_>) -> Result<Kill, String> {
    let rectangle = current(c)?;
    if rectangle.width() == 0 {
        return Err(NO_REGION.into());
    }
    Ok(Kill::rectangle(&rectangle.rows(c.doc().text())?))
}

pub(in crate::commands) fn kill(c: &mut Context<'_>) -> CommandResult {
    let kill = contents(c)?;
    remove(c)?;
    if c.doc().buffer.is_refused() {
        // わけは、コマンドを走らせた所が知らせる
        return Ok(());
    }
    c.editor.kill_ring.push(kill);
    c.export_kill();
    c.echo("Killed rectangle");
    Ok(())
}

pub(in crate::commands) fn copy(c: &mut Context<'_>) -> CommandResult {
    let kill = contents(c)?;
    c.editor.kill_ring.push(kill);
    c.export_kill();
    c.doc().clear_mark();
    c.echo("Copied rectangle");
    Ok(())
}

pub(in crate::commands) fn delete(c: &mut Context<'_>) -> CommandResult {
    remove(c)?;
    c.echo("Deleted rectangle");
    Ok(())
}

fn remove(c: &mut Context<'_>) -> CommandResult {
    let rectangle = current(c)?;
    let mut doc = c.doc();
    let edits = rectangle.delete(doc.text());
    doc.edit(&edits, EditKind::Paste, Point::Before);
    Ok(())
}

/// 右隣へ並べる。カーソルは元の文字の所に残る。
pub(in crate::commands) fn duplicate(c: &mut Context<'_>) -> CommandResult {
    let count = usize::try_from(c.count()).unwrap_or(0);
    let rectangle = current(c)?;
    let mut doc = c.doc();
    let edits = rectangle.duplicate(doc.text(), count)?;
    doc.edit(&edits, EditKind::Paste, Point::Before);
    c.echo("Duplicated rectangle");
    Ok(())
}
