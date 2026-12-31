//! バッファの一覧。

use constants::listing::NAME_COLUMNS;
use style::Face;
use text::display_width;

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::lists::listing::LISTS;
use crate::input::keys::keymap::Layer;
use crate::model::buffer::{Buffer, BufferKind};
use crate::model::listing::{Page, Target};

pub(in crate::commands) const LAYER: Layer = Layer("buffer-menu");

pub(in crate::commands) const COMMANDS: &[CommandSpec] =
    &[CommandSpec::new("list-buffers", "List the open buffers", LISTS, list_buffers)];

fn row(cells: [&str; 6]) -> String {
    let [flags, name, size, line, mode, file] = cells;
    // 全角の文字があっても、列をそろえる
    let name = format!("{name}{}", " ".repeat(NAME_COLUMNS.saturating_sub(display_width(name, 1))));
    format!("{flags:3} {name} {size:>9} {line:>7} {mode:12} {file}").trim_end().to_owned()
}

fn list_buffers(c: &mut Context<'_>) -> CommandResult {
    c.editor.remember_point();
    let current = c.editor.source_buffer();
    let headers = ["CRM", "Buffer", "Size", "Line", "Mode", "File"];
    let rules = headers.map(|h| "-".repeat(h.len()));
    let mut page = Page::default();
    for header in [row(headers), row(rules.each_ref().map(String::as_str))] {
        page.line(&header, [(0..header.len(), Face::Heading)], None);
    }
    let is_menu = |b: &Buffer| b.layer == Some(LAYER);
    for (id, buffer) in c.editor.buffers.iter().filter(|(_, b)| !is_menu(b)) {
        let flag = |on: bool, mark| if on { mark } else { ' ' };
        let flags: String =
            [flag(id == current, '.'), flag(buffer.is_modified(), '*'), flag(buffer.read_only, '%')]
                .into_iter()
                .collect();
        let line = buffer.text().line_of(buffer.last_point) + 1;
        let mode = if buffer.kind == BufferKind::Listing { "List" } else { buffer.language.name };
        let file = buffer.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let size = buffer.text().len().to_string();
        let line = row([&flags, &buffer.name, &size, &line.to_string(), mode, &file]);
        page.line(&line, [(4..4 + buffer.name.len(), Face::Function)], Some(Target::Buffer(id)));
    }
    c.editor.show_listing("*Buffer List*", LAYER, page);
    Ok(())
}
