//! 書式のある本文を、読むための形で見せる。
//!
//! 見せるのはふつうの読み取り専用のバッファで、検索もコピーも同じように効く。書式を読むのは裏の仕事
//! `Task::Typeset` で、ここは並べ終わった `document::Sheet` を受け取るだけなので、読み方を替えても変わらない。

mod link;
mod session;

use document::{Format, LineKind};

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::{NONE, TEXT};
use crate::display;
use crate::editor::Editor;
use crate::event::Effect;
use crate::input::dispatch::Step;
use crate::input::keymap::Layer;
use crate::model::buffer::Buffer;
use crate::outside::files::{OpenPlan, OpenUse, Pane};
use crate::outside::host::Host;
use link::Target;

pub use link::linked_file;
pub(crate) use session::Previews;

pub(super) const LAYER: Layer = Layer("preview");

/// モードラインに出す操作。
const ACTIONS: &[(&str, &str)] =
    &[("preview-follow-link", "open link"), ("preview-copy-code", "copy code"), ("preview-quit", "quit")];

const NOT_HERE: &str = "Not in a preview";

pub(super) const COMMANDS: &[&[CommandSpec]] = &[&[
    CommandSpec::new(
        "preview-dispatch",
        "Preview the current buffer; in a preview, go back to its source",
        TEXT,
        |c| {
            if c.editor.buffer().form().is_some() || c.editor.is_preview() {
                return quit(c);
            }
            let format = format_of(c.editor.buffer())?;
            c.editor.show_preview(format, c.host);
            Ok(())
        },
    ),
    CommandSpec::new("preview-markdown", "Preview the current buffer as Markdown", TEXT, |c| {
        show(c, Format::Markdown)
    }),
    CommandSpec::new("preview-text", "Read the current buffer wrapped at words", TEXT, |c| {
        show(c, Format::Text)
    }),
    CommandSpec::new("preview-quit", "Go back to the source of the preview", TEXT, quit),
    CommandSpec::new("preview-follow-link", "Open the link at the cursor", TEXT, |c| {
        let at = c.doc().cursor();
        c.editor.follow_link(at, c.host)
    }),
    CommandSpec::new("preview-next-link", "Move to the next link", NONE, |c| to_link(c, 1)),
    CommandSpec::new("preview-previous-link", "Move to the previous link", NONE, |c| to_link(c, -1)),
    CommandSpec::new("preview-copy-code", "Copy the code block at the cursor", NONE, |c| {
        let doc = c.doc();
        let line = doc.text().line_of(doc.cursor());
        let (id, form) = (doc.view.buffer, doc.buffer.form().cloned().ok_or(NOT_HERE)?);
        let Some(LineKind::Code(code)) = form.looks.get(line).map(|look| look.kind) else {
            return Err("No code block at the cursor".into());
        };
        c.editor.copy_code(id, code, c.host);
        Ok(())
    }),
]];

fn show(c: &mut Context<'_>, format: Format) -> CommandResult {
    if c.editor.is_preview() {
        return Err("This is a preview already".into());
    }
    c.editor.show_preview(format, c.host);
    Ok(())
}

/// 何として読むか。
fn format_of(buffer: &Buffer) -> Result<Format, String> {
    match buffer.language.name {
        "Markdown" => Ok(Format::Markdown),
        "Text" => Ok(Format::Text),
        name => Err(format!("No preview available for {name}")),
    }
}

fn quit(c: &mut Context<'_>) -> CommandResult {
    let e = &mut *c.editor;
    let source = e.features.previews.source_of(e.view().buffer).ok_or("The source is closed")?;
    e.show_buffer(source);
    Ok(())
}

fn to_link(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let direction = c.count() * direction;
    for _ in 0..direction.abs() {
        let at = c.doc().cursor();
        let link = c.editor.link_from(at, direction).ok_or(if direction > 0 {
            "No more links"
        } else {
            "No previous links"
        })?;
        c.doc().set_cursor(link.start);
    }
    Ok(())
}

impl Editor {
    fn is_preview(&self) -> bool {
        self.preview_label(self.view().buffer).is_some()
    }

    /// 本文の `at` にあるリンクを開く。
    pub(crate) fn follow_link(&mut self, at: usize, host: &mut dyn Host) -> CommandResult {
        let buffer = self.buffer();
        let form = buffer.form().cloned().ok_or(NOT_HERE)?;
        let (_, link) =
            form.links.iter().find(|(range, _)| range.contains(&at)).ok_or("No link at the cursor")?;
        match link::resolve(link, buffer.dir()) {
            Some(Target::Anchor(name)) => {
                let line = form.anchors.iter().find(|(anchor, _)| *anchor == name).map(|(_, line)| *line);
                let line = line.ok_or_else(|| format!("No such anchor: #{name}"))?;
                let mut doc = self.doc();
                doc.push_mark();
                let start = doc.text().line_start(line);
                doc.set_cursor(start);
                self.with_rows(self.windows.focus(), host, |rows, view| {
                    view.top = display::clamp(rows, rows.anchor(&rows.row_at(view.cursor)));
                });
            }
            Some(Target::Outside(address)) => self.effects.push(Effect::Browse(address)),
            Some(Target::File(path)) => {
                let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None };
                self.keyboard.steps.push_back(Step::Open(OpenPlan { path, usage }));
            }
            None => return Err(format!("Not opened: {link}")),
        }
        Ok(())
    }
}
