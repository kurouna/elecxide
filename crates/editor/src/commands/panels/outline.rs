//! アウトライン。本文の見出しを木で見せ、カーソルのある見出しを選んでおく。
//!
//! 見出しは裏で求まる。サイドバーを出している間だけ頼む。

use style::Face;

use crate::command::CommandSpec;
use crate::commands::NONE;
use crate::commands::panels::panel::{self, Body, ListSpec, PanelSpec};
use crate::editor::Editor;
use crate::event::Symbol;
use crate::model::buffer::BufferId;
use crate::model::listing::{More, Page, Target};
use crate::model::marks::Marker;
use crate::window::windows::Edge;

#[derive(Debug, Default)]
pub(crate) struct Outline {
    /// どのバッファの見出しか。
    of: Option<BufferId>,
    entries: Vec<Entry>,
    /// 見出しを求められない本文だった。
    is_unsupported: bool,
    version: u64,
}

#[derive(Debug)]
struct Entry {
    symbol: Symbol,
    at: Marker,
    /// 編集しても変わらない、一覧の中の呼び名。
    target: Target,
    /// 一覧での行の項目。上を閉じていれば、見えている上の見出し。
    row: usize,
}

pub(in crate::commands) const OUTLINE: PanelSpec = PanelSpec {
    name: "outline",
    title: "Outline",
    edge: Edge::Right,
    body: Body::List(ListSpec {
        layer: None,
        stamp: |e| vec![e.features.outline.version, u64::from(e.windows.target_view().buffer.0)],
        build,
        follow: |e, _| {
            let view = e.windows.target_view();
            let entries = &e.features.outline.entries;
            let next = entries.partition_point(|entry| entry.at.at() <= view.cursor);
            entries.get(next.checked_sub(1)?).map(|entry| entry.row)
        },
    }),
};

pub(in crate::commands) const COMMANDS: &[CommandSpec] =
    &[CommandSpec::new("outline-view", "Show or hide the headings of this buffer", NONE, |c| {
        panel::toggle(c, &OUTLINE)
    })];

fn build(e: &mut Editor) -> Page {
    let shown = e.windows.target_view().buffer;
    let (outline, panels) = (&mut e.features.outline, &e.features.panels);
    let mut page = Page::default();
    if outline.of != Some(shown) {
        outline.entries.clear();
        return page;
    }
    // 開いている見出しの深さ。これより深いものだけが見える
    let mut closed_at: Option<usize> = None;
    for i in 0..outline.entries.len() {
        let next_depth = outline.entries.get(i + 1).map_or(0, |next| next.symbol.depth);
        let entry = &mut outline.entries[i];
        let Symbol { name, kind, face, depth, .. } = &entry.symbol;
        if closed_at.is_some_and(|closed| *depth > closed) {
            entry.row = page.next_index() - 1;
            continue;
        }
        let is_open = (next_depth > *depth).then(|| panels.is_open(&entry.target, true));
        closed_at = (is_open == Some(false)).then_some(*depth);
        entry.row = page.next_index();
        let more = More {
            depth: *depth,
            is_open,
            tail: Some(((*kind).to_owned(), Face::Comment)),
            hint: format!("{kind} {name}"),
            ..More::default()
        };
        page.node(name, [(0..name.len(), *face)], entry.target.clone(), more);
    }
    page.or_note(if outline.is_unsupported {
        "No outline for this kind of text"
    } else {
        "Nothing to list here"
    })
}

impl Editor {
    /// 見出しの要るバッファ。
    pub fn outlined(&self) -> Option<BufferId> {
        self.features.panels.is_shown(&OUTLINE).then(|| self.windows.target_view().buffer)
    }

    /// 今の本文の見出しが届いた。
    pub(crate) fn outline_found(&mut self, id: BufferId, symbols: Option<Vec<Symbol>>) {
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        let outline = &mut self.features.outline;
        outline.of = Some(id);
        outline.is_unsupported = symbols.is_none();
        outline.version += 1;
        let mut above: Vec<String> = Vec::new();
        let mut used = std::collections::BTreeMap::new();
        let entries = symbols.unwrap_or_default().into_iter().map(|symbol| {
            above.truncate(symbol.depth);
            above.push(symbol.name.clone());
            let name = above.join("\n");
            let count = used.entry(name.clone()).or_insert(0);
            *count += 1;
            Entry {
                target: Target::Symbol { buffer: id, name, nth: *count },
                at: buffer.marker_of_start(symbol.start),
                symbol,
                row: 0,
            }
        });
        outline.entries = entries.collect();
    }

    /// 見出しの今の位置。
    pub(in crate::commands) fn symbol_place(&self, target: &Target) -> Option<Target> {
        let Target::Symbol { buffer, .. } = target else { return None };
        let entry = self.features.outline.entries.iter().find(|entry| entry.target == *target)?;
        Some(Target::Place { buffer: *buffer, at: entry.at.clone() })
    }
}
