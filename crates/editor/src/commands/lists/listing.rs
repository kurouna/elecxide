//! 一覧のバッファを見せる、行を選ぶ、結果を順に訪ねる。何の一覧かは知らない。

use crate::command::{CommandResult, CommandSpec, Context, Prefix, Traits};
use crate::commands::panels::{git_actions, settings_panel};
use crate::commands::{INTERNAL, LAYOUT, TEXT, WINDOWS};
use crate::editor::Editor;
use crate::input::keymap::Layer;
use crate::model::buffer::{Buffer, BufferId, BufferKind};
use crate::model::listing::{Item, Page, Target};
use crate::outside::files::{OpenPlan, OpenUse, Pane, Spot};

const NO_ITEM: &str = "Nothing to visit on this line";

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("listing-visit", "Visit the item on this line", INTERNAL, |c| visit_here(c, false)),
    CommandSpec::new("listing-display", "Show the item on this line in the other pane", INTERNAL, |c| {
        visit_here(c, true)
    }),
    CommandSpec::new("listing-next", "Move to the next item without visiting it", INTERNAL, |c| walk(c, 1)),
    CommandSpec::new("listing-previous", "Move to the previous item without visiting it", INTERNAL, |c| {
        walk(c, -1)
    }),
    CommandSpec::new("quit-window", "Close this pane, or show another buffer", WINDOWS, |c| {
        c.editor.remember_point();
        let active = c.editor.windows.target();
        if !c.editor.windows.delete(active) {
            let other = c.editor.other_buffer();
            c.editor.show_buffer(other);
        }
        Ok(())
    }),
    CommandSpec::new("next-error", "Visit the next match in the results", TEXT, |c| step(c, next(c), false)),
    CommandSpec::new("previous-error", "Visit the previous match in the results", TEXT, |c| {
        step(c, Step::By(-c.count()), false)
    }),
    CommandSpec::new("first-error", "Visit the first match in the results", TEXT, |c| {
        let index = usize::try_from(c.count() - 1).unwrap_or(0);
        step(c, Step::To(index), false)
    }),
    CommandSpec::new("next-error-no-select", "Show the next match in the other pane", TEXT, |c| {
        step(c, next(c), true)
    }),
    CommandSpec::new("previous-error-no-select", "Show the previous match in the other pane", TEXT, |c| {
        step(c, Step::By(-c.count()), true)
    }),
];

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
pub(in crate::commands) fn here(editor: &Editor) -> Option<usize> {
    let buffer = editor.buffer();
    buffer.listing.as_ref()?.at_line(buffer.text().line_of(editor.view().cursor))
}

fn walk(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let steps = c.count() * direction;
    let buffer = c.editor.buffer();
    let listing = buffer.listing.as_ref().ok_or(NO_ITEM)?;
    let index = match listing.near(buffer.text().line_of(c.editor.view().cursor)) {
        Ok(here) => here as i64 + steps,
        // 項目の無い行からは、次の項目が 1 つ目
        Err(next) => next as i64 + if steps > 0 { steps - 1 } else { steps },
    };
    let target = usize::try_from(index).ok().and_then(|i| listing.get(i));
    let at = buffer.text().line_start(target.ok_or("No more matches")?.0);
    c.doc().set_cursor(at);
    Ok(())
}

/// `differs` になる項目まで動く。
pub(in crate::commands) fn step_to_item(
    c: &mut Context<'_>,
    direction: i64,
    differs: fn(&Target, &Target) -> bool,
) -> CommandResult {
    let buffer = c.editor.buffer();
    let listing = buffer.listing.as_ref().ok_or(NO_ITEM)?;
    let from = listing.near(buffer.text().line_of(c.editor.view().cursor));
    let start = from.ok().and_then(|i| listing.get(i));
    let (Ok(at) | Err(at)) = from;
    let mut others: Box<dyn Iterator<Item = usize>> =
        if direction > 0 { Box::new(at..listing.len()) } else { Box::new((0..at).rev()) };
    let is_other = |target| start.is_none_or(|(_, start)| differs(start, target));
    let found = others.find_map(|i| listing.get(i).filter(|(_, target)| is_other(target)));
    let at = buffer.text().line_start(found.ok_or("No more matches")?.0);
    c.doc().set_cursor(at);
    Ok(())
}

/// 結果の一覧を、最後に訪ねた所から進める。一覧の中にいるなら、カーソルのある行から。
fn step(c: &mut Context<'_>, step: Step, stay: bool) -> CommandResult {
    let active = c.editor.view().buffer;
    let is_results = c.editor.buffer().listing.as_ref().is_some_and(|l| l.is_results);
    let list = if is_results { Some(active) } else { c.editor.features.results };
    let list = list.filter(|id| c.editor.buffers.contains(*id)).ok_or("No results to visit")?;
    let listing = c.editor.buffers[list].listing.as_ref().ok_or("No results to visit")?;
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
    let target = c.editor.buffers[list].listing.as_ref().and_then(|l| l.get(index));
    let (line, target) = target.map(|(line, t)| (line, t.clone())).ok_or(NO_ITEM)?;
    let is_open = |id: &BufferId| c.editor.buffers.contains(*id);
    if let Target::Place { buffer, .. } | Target::Buffer(buffer) | Target::Command { buffer, .. } = &target
        && !is_open(buffer)
    {
        return Err("The buffer no longer exists".into());
    }
    let is_in_list = c.editor.view().buffer == list;
    let pane = if is_in_list { Pane::Beside { stay } } else { Pane::Here };
    if c.editor.windows.focused_dock().is_some() {
        return choose(c, target, stay);
    }
    c.editor.follow(list, line, index);
    match target {
        Target::Buffer(id) => c.editor.visit(id, Pane::Here, None),
        Target::Command { name, buffer } => {
            c.editor.visit(buffer, Pane::Beside { stay: false }, None);
            let spec = c.editor.catalog.get(name).ok_or(format!("No such command: {name}"))?;
            c.editor.run(spec, c.prefix, Vec::new(), c.host);
        }
        Target::Place { buffer, at } => {
            c.editor.features.results = Some(list);
            c.editor.visit(buffer, pane, Some(&Spot::At(at)));
        }
        Target::File { path, spot } => {
            if c.editor.buffers[list].listing.as_ref().is_some_and(|l| l.is_results) {
                c.editor.features.results = Some(list);
            }
            let pane = if spot.is_some() { pane } else { Pane::Here };
            c.editor.start_opening(OpenPlan { path, usage: OpenUse::Visit { read_only: false, pane, spot } });
        }
        Target::Run { .. }
        | Target::Folder(_)
        | Target::Symbol { .. }
        | Target::Git { .. }
        | Target::Section(_)
        | Target::Setting(_) => {}
    }
    Ok(())
}

/// サイドバーの項目を使う。`stay` なら、本文のペインに見せるだけ。
fn choose(c: &mut Context<'_>, target: Target, stay: bool) -> CommandResult {
    if let Target::Folder(_) | Target::Section(_) = target {
        c.editor.toggle_fold();
        return Ok(());
    }
    if let Target::Setting(key) = target {
        return settings_panel::change(c, key);
    }
    if let Target::Git { root, item } = target {
        return git_actions::choose(c, &root, item, stay);
    }
    let target = c.editor.symbol_place(&target).unwrap_or(target);
    let pane = if stay { Pane::Peek } else { Pane::Here };
    if !stay {
        c.editor.leave_panel(true);
    }
    match target {
        Target::Buffer(id) => c.editor.visit(id, pane, None),
        Target::Place { buffer, at } => c.editor.visit(buffer, pane, Some(&Spot::At(at))),
        Target::File { path, spot } => {
            c.editor.start_opening(OpenPlan { path, usage: OpenUse::Visit { read_only: false, pane, spot } });
        }
        Target::Command { .. } | Target::Run { .. } if stay => return Err("Nothing to show".into()),
        Target::Folder(_)
        | Target::Symbol { .. }
        | Target::Git { .. }
        | Target::Section(_)
        | Target::Setting(_) => {}
        Target::Command { name, .. } => run_named(c, name, Vec::new())?,
        Target::Run { name, arg } => run_named(c, name, vec![arg])?,
    }
    Ok(())
}

fn run_named(c: &mut Context<'_>, name: &str, args: Vec<String>) -> CommandResult {
    let spec = c.editor.catalog.get(name).ok_or(format!("No such command: {name}"))?;
    c.editor.run(spec, None, args, c.host);
    Ok(())
}

/// カーソルのある行の行き先。
pub(in crate::commands) fn item_here(editor: &Editor) -> Option<Target> {
    editor.item_here().map(|item| item.target.clone())
}

impl Editor {
    /// カーソルのある行の項目。
    pub(crate) fn item_here(&self) -> Option<&Item> {
        self.buffer().listing.as_ref()?.item(here(self)?).map(|(_, item)| item)
    }

    /// カーソルのある行に行き先がある。
    pub(crate) fn is_on_item(&self) -> bool {
        here(self).is_some()
    }

    /// 項目を訪ねたことにし、一覧を出しているペインのカーソルを合わせる。
    fn follow(&mut self, list: BufferId, line: usize, index: usize) {
        let Some(buffer) = self.buffers.get_mut(list) else { return };
        if let Some(listing) = &mut buffer.listing {
            listing.current = Some(index);
        }
        let at = buffer.text().line_start(line);
        for id in self.windows.ids() {
            if let Some(view) = self.windows.view_mut(id).filter(|v| v.buffer == list) {
                view.cursor = at;
                self.display.reveals.push(id);
            }
        }
    }

    /// 一覧ではない、最後に使ったバッファ。一覧はこのバッファについて作る。
    pub(in crate::commands) fn source_buffer(&self) -> BufferId {
        let is_source = |id: &BufferId| self.buffers[*id].kind != BufferKind::Listing;
        self.buffers.recent().find(is_source).unwrap_or(self.view().buffer)
    }

    /// 一覧を別のペインに出して選ぶ。同じ名前の一覧があれば中身を入れ替える。
    pub(in crate::commands) fn show_listing(&mut self, name: &str, layer: Layer, page: Page) -> BufferId {
        let id = self.fill_listing(name, layer, page);
        self.select_window_for(id);
        self.show_buffer(id);
        let at = self.buffers[id].first_item();
        self.doc().set_cursor(at);
        id
    }

    /// 一覧を作るか、同じ名前の一覧の中身を入れ替える。まだ見せない。
    pub(in crate::commands) fn fill_listing(&mut self, name: &str, layer: Layer, page: Page) -> BufferId {
        let old = self.buffers.find(|b| b.kind == BufferKind::Listing && b.name == name);
        let id = old.unwrap_or_else(|| self.buffers.add(Buffer::listing(name, self.env.line_ending)));
        let Some(buffer) = self.buffers.get_mut(id) else { return id };
        buffer.fill(page, layer);
        self.follow_edits();
        id
    }

    /// 一覧の終わりに続ける。見ている位置は変えない。
    pub(in crate::commands) fn extend_listing(&mut self, id: BufferId, page: Page) {
        if let Some(buffer) = self.buffers.get_mut(id).filter(|_| !page.is_empty()) {
            buffer.extend(page);
        }
    }
}

/// 一覧の上では使えないコマンドに付ける。
pub(in crate::commands) fn not_in_listing(editor: &Editor) -> CommandResult {
    if editor.buffer().kind == BufferKind::Listing { Err("Not available in a list".into()) } else { Ok(()) }
}

pub(in crate::commands) const LISTS: Traits = LAYOUT;
