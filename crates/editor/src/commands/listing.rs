//! 一覧のバッファを見せる、行を選ぶ、結果を順に訪ねる。何の一覧かは知らない。

use super::{INTERNAL, NONE, WINDOWS};
use crate::command::{CommandResult, CommandSpec, Context, Prefix, Traits};
use crate::display;
use crate::editor::Editor;
use crate::input::keymap::Layer;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::highlight::Highlights;
use crate::model::listing::{Page, Target};
use crate::window::layout::{Axis, WindowId};

const NO_ITEM: &str = "Nothing to visit on this line";

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("listing-visit", "Visit the item on this line", VISITS, |c| visit_here(c, false)),
    CommandSpec::new("listing-display", "Show the item on this line in the other pane", VISITS, |c| {
        visit_here(c, true)
    }),
    CommandSpec::new("listing-next", "Move to the next item without visiting it", INTERNAL, |c| walk(c, 1)),
    CommandSpec::new("listing-previous", "Move to the previous item without visiting it", INTERNAL, |c| {
        walk(c, -1)
    }),
    CommandSpec::new("quit-window", "Close this pane, or show another buffer", WINDOWS, |c| {
        c.editor.remember_point();
        let active = c.editor.windows.active();
        if !c.editor.windows.delete(active) {
            let other = c.editor.other_buffer();
            c.editor.show_buffer(other);
        }
        Ok(())
    }),
    CommandSpec::new("next-error", "Visit the next match in the results", WINDOWS, |c| {
        step(c, next(c), false)
    }),
    CommandSpec::new("previous-error", "Visit the previous match in the results", WINDOWS, |c| {
        step(c, Step::By(-c.count()), false)
    }),
    CommandSpec::new("first-error", "Visit the first match in the results", WINDOWS, |c| {
        let index = usize::try_from(c.count() - 1).unwrap_or(0);
        step(c, Step::To(index), false)
    }),
    CommandSpec::new("next-error-no-select", "Show the next match in the other pane", WINDOWS, |c| {
        step(c, next(c), true)
    }),
    CommandSpec::new("previous-error-no-select", "Show the previous match in the other pane", WINDOWS, |c| {
        step(c, Step::By(-c.count()), true)
    }),
];

const VISITS: Traits = INTERNAL.union(WINDOWS);

enum Step {
    By(i64),
    To(usize),
}

/// `C-u` だけなら先頭からやり直す。
fn next(c: &Context<'_>) -> Step {
    if let Some(Prefix::Universal(_)) = c.prefix { Step::To(0) } else { Step::By(c.count()) }
}

fn visit_here(c: &mut Context<'_>, stay: bool) -> CommandResult {
    let (list, index) = (c.editor.view().buffer, here(c.editor).ok_or(NO_ITEM)?);
    visit(c, list, index, stay)
}

/// カーソルのある行の項目。
fn here(editor: &Editor) -> Option<usize> {
    let buffer = editor.buffer();
    buffer.listing.as_ref()?.at_line(buffer.text().line_of(editor.view().cursor))
}

fn walk(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let steps = c.count() * direction;
    let buffer = c.editor.buffer();
    let listing = buffer.listing.as_ref().ok_or(NO_ITEM)?;
    let line = buffer.text().line_of(c.editor.view().cursor) as i64;
    let last = listing.len() as i64 - 1;
    let now = here(c.editor).map_or(line, |i| i as i64);
    let target = usize::try_from(now + steps).ok().and_then(|i| listing.get(i));
    let (line, _) = target.filter(|_| now + steps <= last).ok_or("No more matches")?;
    let at = buffer.text().line_start(line);
    c.doc().set_cursor(at);
    Ok(())
}

/// 結果の一覧を、最後に訪ねた所から進める。一覧の中にいるなら、カーソルのある行から。
fn step(c: &mut Context<'_>, step: Step, stay: bool) -> CommandResult {
    let active = c.editor.view().buffer;
    let is_results = c.editor.buffer().listing.as_ref().is_some_and(|l| l.layer == Layer::Occur);
    let list = if is_results { Some(active) } else { c.editor.results };
    let list = list.filter(|id| c.editor.buffers.contains_key(id)).ok_or("No results to visit")?;
    let listing = c.editor.buffers[&list].listing.as_ref().ok_or("No results to visit")?;
    let from = match here(c.editor).filter(|_| is_results) {
        // 開いたばかりなら、最初の項目もまだ訪ねていない
        Some(0) if listing.current.is_none() => None,
        Some(index) => Some(index),
        None => listing.current,
    };
    let index = match (step, from) {
        (Step::To(index), _) => index as i64,
        (Step::By(n), Some(from)) => from as i64 + n,
        (Step::By(n), None) if n > 0 => n - 1,
        (Step::By(_), None) => -1,
    };
    match usize::try_from(index) {
        Err(_) => Err("Moved back before first match".into()),
        Ok(index) if index >= listing.len() => Err("Moved past last match".into()),
        Ok(index) => visit(c, list, index, stay),
    }
}

/// 項目を訪ねる。`stay` なら、見せるだけで今のペインに残る。
fn visit(c: &mut Context<'_>, list: BufferId, index: usize, stay: bool) -> CommandResult {
    let target = c.editor.buffers[&list].listing.as_ref().and_then(|l| l.get(index));
    let (line, target) = target.map(|(line, t)| (line, t.clone())).ok_or(NO_ITEM)?;
    let (Target::Place { buffer, .. } | Target::Buffer(buffer) | Target::Command { buffer, .. }) = target;
    if !c.editor.buffers.contains_key(&buffer) {
        return Err("The buffer no longer exists".into());
    }
    let from = c.editor.windows.active();
    let is_in_list = c.editor.view().buffer == list;
    match target {
        Target::Buffer(id) => c.editor.show_buffer(id),
        Target::Command { name, buffer } => {
            c.editor.select_window_for(buffer);
            c.editor.show_buffer(buffer);
            let spec = c.editor.catalog.get(name).ok_or(format!("No such command: {name}"))?;
            c.editor.run(spec, c.prefix, Vec::new(), c.host);
        }
        Target::Place { buffer, at } => {
            if is_in_list {
                c.editor.select_window_for(buffer);
            }
            c.editor.show_buffer(buffer);
            let at = at.at();
            let mut doc = c.doc();
            doc.push_mark();
            doc.set_cursor(at);
            let line = doc.text().line_range(doc.text().line_of(at));
            let locus = doc.buffer.span(line);
            c.editor.locus = Some((buffer, locus));
            c.editor.results = Some(list);
            reveal(c, c.editor.windows.active());
        }
    }
    follow(c, list, line);
    if let Some(listing) = c.editor.buffers.get_mut(&list).and_then(|b| b.listing.as_mut()) {
        listing.current = Some(index);
    }
    if stay {
        c.editor.windows.select(from);
    }
    Ok(())
}

/// 一覧を出しているペインのカーソルを、訪ねた行に合わせる。
fn follow(c: &mut Context<'_>, list: BufferId, line: usize) {
    let Some(buffer) = c.editor.buffers.get(&list) else { return };
    let at = buffer.text().line_start(line);
    for id in c.editor.windows.ids() {
        if let Some(view) = c.editor.windows.view_mut(id).filter(|v| v.buffer == list) {
            view.cursor = at;
            reveal(c, id);
        }
    }
}

fn reveal(c: &mut Context<'_>, window: WindowId) {
    c.editor.with_rows(window, c.host, |rows, view| display::reveal_cursor(rows, view, 0));
}

impl Editor {
    /// 一覧ではない、最後に使ったバッファ。一覧はこのバッファについて作る。
    pub(super) fn source_buffer(&self) -> BufferId {
        let is_source = |id: &&BufferId| self.buffers[id].kind != BufferKind::Listing;
        self.recent.iter().find(is_source).copied().unwrap_or(self.view().buffer)
    }

    /// 一覧を別のペインに出して選ぶ。同じ名前の一覧があれば中身を入れ替える。
    pub(super) fn show_listing(&mut self, name: &str, layer: Layer, page: Page) {
        let (text, spans, listing) = page.finish(layer);
        let max_undo = self.options.max_undo;
        let old = self.buffers.iter().find(|(_, b)| b.kind == BufferKind::Listing && b.name == name);
        let id = match old.map(|(id, _)| *id) {
            Some(id) => id,
            None => self.add_buffer(Buffer::listing(name, self.env.line_ending, max_undo)),
        };
        let Some(buffer) = self.buffers.get_mut(&id) else { return };
        let first = listing.get(0).map_or(0, |(line, _)| line);
        buffer.fill(text, listing, max_undo);
        let at = buffer.text().line_start(first);
        let seq = buffer.log().seq();
        self.highlights.insert(id, Highlights::new(seq, spans));
        self.follow_edits();
        self.select_window_for(id);
        self.show_buffer(id);
        self.doc().set_cursor(at);
    }

    /// そのバッファを見せるペインを選ぶ。もう見せているペイン、別のペイン、無ければ下に分けたペイン。
    fn select_window_for(&mut self, id: BufferId) {
        if self.view().buffer == id {
            return;
        }
        let shows = |w: &WindowId| self.windows.view(*w).is_some_and(|v| v.buffer == id);
        match self.windows.ids().into_iter().find(shows) {
            Some(window) => {
                self.remember_point();
                self.windows.select(window);
            }
            None => self.select_other_window(Axis::Column),
        }
    }
}

/// 一覧の上では使えないコマンドに付ける。
pub(super) fn not_in_listing(editor: &Editor) -> CommandResult {
    if editor.buffer().kind == BufferKind::Listing { Err("Not available in a list".into()) } else { Ok(()) }
}

pub(super) const LISTS: Traits = NONE.union(WINDOWS);
