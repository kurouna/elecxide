//! 一致する行の一覧。

use constants::listing::{OCCUR_LINE_BYTES, OCCUR_MAX_LINES};
use text::Pattern;

use super::listing::{LISTS, not_in_listing};
use crate::command::{Accepts, ArgSpec, CommandResult, CommandSpec, Context, Picker, Source};
use crate::display::face::Face;
use crate::input::keymap::Layer;
use crate::model::buffer::Buffer;
use crate::model::listing::{Page, Target};

const HISTORY: &str = "occur";

pub(super) const COMMANDS: &[CommandSpec] =
    &[CommandSpec::new("occur", "List the lines matching a string", LISTS, occur)
        .requires(not_in_listing)
        .args(&[ArgSpec::new(
            Source::Pick(&Picker {
                history: HISTORY,
                candidates: |_, _| Vec::new(),
                accepts: Accepts::Anything,
            }),
            |_| "List lines matching: ".into(),
        )
        .initial(|ask| ask.editor.history.get(HISTORY).and_then(|h| h.first()).cloned().unwrap_or_default())
        .check(|_, typed| if typed.is_empty() { Err("Type a string".into()) } else { Ok(typed) })])];

fn occur(c: &mut Context<'_>) -> CommandResult {
    let query = c.arg(0).to_owned();
    let pattern = Pattern::literal(&query, c.editor.options.case_sensitive_search);
    let id = c.editor.view().buffer;
    let Some(buffer) = c.editor.buffers.get_mut(&id) else { return Ok(()) };
    let (page, total) = matching_lines(buffer, &pattern, |at| Target::Place { buffer: id, at });
    let name = buffer.name.clone();
    c.echo(match total {
        Some(0) => return Err(format!("No matches for \"{query}\"")),
        Some(1) => format!("1 match for \"{query}\" in buffer {name}"),
        Some(n) => format!("{n} matches for \"{query}\" in buffer {name}"),
        None => format!("Showing first {} matching lines for \"{query}\" in buffer {name}", page.len()),
    });
    c.editor.show_listing("*Occur*", Layer::Occur, page);
    c.editor.results = Some(c.editor.view().buffer);
    Ok(())
}

/// 一致する行を 1 行に 1 項目で並べる。一致の総数は、上限で打ち切ったら `None`。
fn matching_lines(
    buffer: &mut Buffer,
    pattern: &Pattern,
    target: impl Fn(crate::model::marker::Marker) -> Target,
) -> (Page, Option<usize>) {
    let text = buffer.text().clone();
    let (mut page, mut total, mut from, mut line_end) = (Page::default(), 0, 0, None);
    while let Some(found) = pattern.find_forward(&text, from) {
        total += 1;
        from = found.end;
        if line_end.is_some_and(|end| found.start <= end) {
            continue;
        }
        if page.len() == OCCUR_MAX_LINES {
            return (page, None);
        }
        let line = text.line_of(found.start);
        let range = text.line_range(line);
        line_end = Some(range.end);
        let shown = range.start..text.floor(range.end.min(range.start + OCCUR_LINE_BYTES));
        let rest = if shown.end < range.end { "…" } else { "" };
        let content = text.slice(shown);
        let number = format!("{}:", line + 1);
        let at = number.len();
        let mut spans = vec![(0..at, Face::Number)];
        spans.extend(pattern.matches_in(&content).map(|m| (at + m.start..at + m.end, Face::Match)));
        page.line(&format!("{number}{content}{rest}"), spans, Some(target(buffer.marker(found.start))));
    }
    (page, Some(total))
}
