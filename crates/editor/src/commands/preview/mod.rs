//! 書式のある本文を、読むための形で見せる。
//!
//! 見せるのはふつうの読み取り専用のバッファで、検索もコピーも同じように効く。書式を読むのは裏の仕事
//! `Task::Typeset` で、ここは並べ終わった `document::Sheet` を受け取るだけなので、読み方を替えても変わらない。

mod link;
pub(in crate::commands) mod looks;
mod paper;
mod session;

use document::{Form, Format, LineKind};

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::commands::{NONE, TEXT, about};
use crate::display;
use crate::editor::Editor;
use crate::event::{Effect, Reply, Task};
use crate::input::dispatch::Step;
use crate::model::buffer::Buffer;
use crate::model::layer::Layer;
use crate::outside::files::OpenPlan;
use crate::outside::host::Host;
use link::Target;

pub use link::linked_file;
pub(crate) use paper::Exports;
pub(crate) use session::Previews;

pub(super) const LAYER: Layer = Layer("preview");

/// モードラインに出す操作。
const fn actions(format: Format) -> &'static [(&'static str, &'static str)] {
    match format {
        Format::Markdown | Format::Text => &[
            ("preview-follow-link", "open link"),
            ("preview-copy-code", "copy code"),
            ("preview-quit", "quit"),
        ],
        Format::Html => &[
            ("preview-follow-link", "open link"),
            ("browse-url-of-file", "browser"),
            ("preview-quit", "quit"),
        ],
    }
}

const NOT_HERE: &str = "Not in a preview";
const NO_LINK: &str = "No link at the cursor";

pub(super) const COMMANDS: &[&[CommandSpec]] = &[SHOWING, paper::COMMANDS];

const SHOWING: &[CommandSpec] = &[
    CommandSpec::new(
        "preview-dispatch",
        "Preview the current buffer; in a preview, go back to its source",
        TEXT,
        |c| {
            if c.editor.is_preview() {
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
    CommandSpec::new("preview-html", "Preview the current buffer as HTML, without its styles", TEXT, |c| {
        show(c, Format::Html)
    }),
    CommandSpec::new("browse-url-of-file", "Open this HTML file in the web browser", TEXT, browse),
    CommandSpec::new("navigate-url", "Open a web address in the web browser", TEXT, |c| {
        let address = link::web_address(c.arg(0))
            .ok_or("Not a web address: type a host, or an address that starts with http:// or https://")?;
        c.editor.effects.push(Effect::Browse(address));
        Ok(())
    })
    .args(&[ArgSpec::new(Source::Text("url"), |_| "URL: ".into())]),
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
];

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
        "HTML" => Ok(Format::Html),
        "Text" => Ok(Format::Text),
        name => Err(format!("No preview available for {name}")),
    }
}

/// スタイルやスクリプトも効いた見た目は、ブラウザに任せる。
fn browse(c: &mut Context<'_>) -> CommandResult {
    let e = &mut *c.editor;
    let here = e.view().buffer;
    let id = if e.is_preview() {
        e.features.previews.source_of(here).ok_or("The source is closed")?
    } else {
        here
    };
    let source = &e.buffers[id];
    let is_html = e.features.previews.format_of(here) == Some(Format::Html) || source.language.name == "HTML";
    if !is_html {
        return Err("Not an HTML file".into());
    }
    let path = source.path.clone().ok_or("Save this buffer to a file first")?;
    e.start(Task::BrowseFile(path), Some(id), |e, answer, _| {
        let is_changed = answer.owner.and_then(|id| e.buffers.get(id)).is_some_and(Buffer::is_modified);
        match answer.reply {
            Reply::Done(Err(reason)) => e.echo(reason),
            _ if is_changed => e.echo("Opened the saved file, without the unsaved changes"),
            _ => e.echo("Opened in the browser"),
        }
    });
    Ok(())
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
    /// 元が閉じられていても、プレビューはプレビュー。
    fn is_preview(&self) -> bool {
        self.buffer().layer == Some(LAYER)
    }

    /// 本文の `at` にあるリンクを開く。
    pub(crate) fn follow_link(&mut self, at: usize, host: &mut dyn Host) -> CommandResult {
        let buffer = self.buffer();
        let form = buffer.form().cloned().ok_or(NO_LINK)?;
        let (_, link) = form.links.iter().find(|(range, _)| range.contains(&at)).ok_or(NO_LINK)?;
        if self.is_agent_talk() {
            return self.press_agent_talk(link, host);
        }
        if let Some(command) = about::command_of(buffer, link) {
            self.run_named(&command, Vec::new(), host);
            return Ok(());
        }
        self.open_link(link, &form, host)
    }

    /// 書かれた行き先を開く。`form` は、今のバッファの見せ方。
    pub(in crate::commands) fn open_link(
        &mut self,
        link: &str,
        form: &Form,
        host: &mut dyn Host,
    ) -> CommandResult {
        match link::resolve(link, self.buffer().dir()) {
            Some(Target::Anchor(name)) => {
                let line = form.anchors.iter().find(|(anchor, _)| *anchor == name).map(|(_, line)| *line);
                let line = line.ok_or_else(|| format!("No such anchor: #{name}"))?;
                let mut doc = self.doc();
                doc.leave_mark();
                let start = doc.text().line_start(line);
                doc.set_cursor(start);
                self.with_rows(self.windows.focus(), host, |rows, view| {
                    view.top = display::clamp(rows, rows.anchor(&rows.row_at(view.cursor)));
                });
            }
            Some(Target::Outside(address)) => self.effects.push(Effect::Browse(address)),
            Some(Target::File(path)) => {
                self.keyboard.steps.push_back(Step::Open(OpenPlan::here(path)));
            }
            None => return Err(format!("Not opened: {link}")),
        }
        Ok(())
    }
}
