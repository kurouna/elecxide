//! 編集の履歴。新しいものを上に並べ、選んだ編集を終えた時へ、戻すかやり直すかして移る。

use std::ops::Range;

use constants::display::UNDO_SUMMARY_CHARS;
use style::Face;

use crate::command::{ArgSpec, CommandSpec, Source};
use crate::commands::panels::panel::{self, Body, ListSpec, PanelSpec};
use crate::commands::{INTERNAL, NONE, READ_ONLY};
use crate::editor::Editor;
use crate::model::listing::{More, Page, Target};
use crate::model::undo::Moment;
use crate::window::windows::Edge;

const GO: &str = "undo-go-to";

pub(in crate::commands) const HISTORY: PanelSpec = PanelSpec {
    name: "undo-history",
    title: "Undo History",
    edge: Edge::Right,
    body: Body::List(ListSpec {
        layer: None,
        stamp: |e| {
            let id = e.windows.target_view().buffer;
            let buffer = &e.buffers[id];
            vec![
                u64::from(id.0),
                buffer.log().seq(),
                buffer.undo_steps() as u64,
                u64::from(buffer.is_modified()),
            ]
        },
        build,
        follow: |e, _| Some(e.buffers[e.windows.target_view().buffer].history.now_at()),
    }),
};

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("browse-undo-history", "Show or hide the edits of this buffer", NONE, |c| {
        panel::toggle(c, &HISTORY)
    }),
    CommandSpec::new(GO, "Undo or redo to one moment of the history", INTERNAL, |c| {
        let moment = c.arg(0).parse().map_err(|_| "Not a moment of the history")?;
        let mut doc = c.doc();
        if doc.buffer.read_only {
            return Err(READ_ONLY.into());
        }
        if doc.go_to(moment) { Ok(()) } else { Err("This edit is no longer in the history".into()) }
    })
    .args(&[ArgSpec::new(Source::Text(""), |_| "Moment: ".into())]),
];

fn build(e: &mut Editor) -> Page {
    let buffer = &e.buffers[e.windows.target_view().buffer];
    let mut page = Page::default();
    for moment in buffer.moments() {
        let (text, spans) = summary(&moment);
        let more = More {
            tail: match (moment.is_current, moment.is_saved) {
                (true, true) => Some(("● saved".to_owned(), Face::Modified)),
                (true, false) => Some(("●".to_owned(), Face::Modified)),
                (false, true) => Some(("saved".to_owned(), Face::Comment)),
                (false, false) => None,
            },
            hint: match moment.edits {
                0 => "The text before the first edit".into(),
                1 => "Enter goes to the text just after this edit".into(),
                n => format!("Enter goes to the text just after these {n} edits"),
            },
            ..More::default()
        };
        page.node(&text, spans, Target::Run { name: GO, arg: moment.id.to_string() }, more);
    }
    page
}

/// 本文を 1 行に収める。
fn short(s: &str) -> String {
    let shown = s.chars().map(|c| {
        if c == '\n' {
            '⏎'
        } else if c.is_control() {
            ' '
        } else {
            c
        }
    });
    let mut shown: String = shown.take(UNDO_SUMMARY_CHARS + 1).collect();
    if shown.chars().count() > UNDO_SUMMARY_CHARS {
        shown.pop();
        shown.push('…');
    }
    shown
}

/// 1 行で見せる中身と、その色。これから先の編集は控えめにする。
fn summary(moment: &Moment) -> (String, Vec<(Range<usize>, Face)>) {
    if moment.edits == 0 {
        let text = "Original text".to_owned();
        return (text.clone(), vec![(0..text.len(), Face::Heading)]);
    }
    let mut text = String::new();
    let mut spans = Vec::new();
    for (mark, part, face) in [("−", &moment.removed, Face::Removed), ("+", &moment.inserted, Face::Added)]
    {
        if part.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        let start = text.len();
        text.push_str(mark);
        text.push_str(&short(part));
        spans.push((start..text.len(), if moment.is_undone { Face::Comment } else { face }));
    }
    (text, spans)
}
