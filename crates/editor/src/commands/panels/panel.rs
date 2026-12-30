//! サイドバーを出す、選ぶ、隠す。何の一覧かは知らない。
//!
//! 中身は [`Page`] で、行ごとの行き先を持つ。元の状態の版が変わったときだけ作り直し、
//! 選んでいた行は行き先で見つけ直す。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::INTERNAL;
use crate::commands::lists::bookmark;
use crate::commands::lists::listing::here;
use crate::commands::panels::{files, git_panel, outline, settings_panel, undo};
use crate::commands::text::kill;
use crate::commands::text::register;
use crate::editor::Editor;
use crate::event::Effect;
use crate::input::keymap::Layer;
use crate::model::buffer::{Buffer, BufferId};
use crate::model::listing::{GitItem, Listing, Page, Target};
use crate::model::view::View;
use crate::window::layout::WindowId;
use crate::window::windows::Edge;

/// どのサイドバーでも使うキー。
pub(crate) const LAYER: Layer = Layer("panel");

/// 出しておくものを覚える名前。
const PINNED: &str = "pinnedPanels";

/// 左右の幅を覚える名前。
pub(crate) const WIDTHS: &str = "panelWidths";

/// サイドバーの種類。並びは、起動したときに出す順。
const PANELS: &[&PanelSpec] = &[
    &files::FILES,
    &git_panel::GIT,
    &bookmark::BOOKMARKS,
    &outline::OUTLINE,
    &undo::HISTORY,
    &settings_panel::SETTINGS,
    &bookmark::RECENT,
    &kill::RING,
    &register::PANEL,
];

#[derive(Debug)]
pub(crate) struct PanelSpec {
    /// 書き残す名前。
    pub name: &'static str,
    pub title: &'static str,
    pub edge: Edge,
    /// このサイドバーだけのキー。
    pub layer: Option<Layer>,
    /// 中身の元になる状態の版を並べたもの。1 つでも違っていれば作り直す。
    pub stamp: fn(&Editor) -> Vec<u64>,
    /// 時間の掛かるものは、ここで裏の仕事を頼み、届くまでは手元にあるものを見せる。届けば版が変わる。
    pub build: fn(&mut Editor) -> Page,
    /// 本文で今いる所に当たる項目。変わるたびに、選んでいないサイドバーの行を合わせる。
    pub follow: fn(&Editor, &Listing) -> Option<usize>,
}

/// 本文に合わせて動くことのない一覧。
pub(crate) const STAYS: fn(&Editor, &Listing) -> Option<usize> = |_, _| None;

#[derive(Debug)]
struct Panel {
    spec: &'static PanelSpec,
    buffer: BufferId,
    /// 出ているなら、そのペイン。
    window: Option<WindowId>,
    /// 中身を作ったときの版。
    stamp: Option<Vec<u64>>,
    /// 最後に合わせた項目。
    followed: Option<Target>,
    /// 確定しても、やめても、出したままにする。
    is_pinned: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Panels {
    all: BTreeMap<&'static str, Panel>,
    /// 標準と違う向きにした、行の開け閉め。行き先で見分ける。
    folds: Vec<(Target, bool)>,
    /// 開け閉めするたびに増える。
    fold_version: u64,
    /// 試しに見せる前の、本文のペイン。
    origin: Option<(WindowId, View)>,
}

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(
        "panel-leave",
        "Go back to the text, and hide this panel unless pinned",
        INTERNAL,
        |c| {
            if c.doc().view.is_mark_active() {
                c.doc().clear_mark();
                return Ok(());
            }
            c.editor.leave_panel(false);
            Ok(())
        },
    ),
    CommandSpec::new("panel-forward", "Open this line, go into it, or show its item", INTERNAL, |c| {
        let (index, item) = here(c.editor).zip(c.editor.item_here()).ok_or("Nothing on this line")?;
        match item.is_open() {
            Some(false) => c.editor.toggle_fold(),
            Some(true) => return go(c, index + 1),
            None => return run(c, "listing-display"),
        }
        Ok(())
    }),
    CommandSpec::new("panel-back", "Close this line, or go to the line above it", INTERNAL, |c| {
        let (index, item) = here(c.editor).zip(c.editor.item_here()).ok_or("Nothing on this line")?;
        if item.is_open() == Some(true) {
            c.editor.toggle_fold();
            return Ok(());
        }
        let parent = c.editor.buffer().listing.as_ref().and_then(|l| l.parent_of(index));
        parent.map_or(Ok(()), |parent| go(c, parent))
    }),
    CommandSpec::new("panel-toggle-fold", "Open or close this line", INTERNAL, |c| {
        c.editor.toggle_fold();
        Ok(())
    }),
    CommandSpec::new("panel-reveal", "Show this file in the file manager", INTERNAL, |c| {
        let path = path_here(c.editor).ok_or("No file here")?;
        c.editor.effects.push(Effect::Reveal(path));
        Ok(())
    }),
    CommandSpec::new("panel-toggle-pin", "Keep this panel open, or stop keeping it", INTERNAL, |c| {
        let window = c.editor.windows.focus();
        let panel = c.editor.features.panels.at_mut(window).ok_or("Not in a panel")?;
        panel.is_pinned = !panel.is_pinned;
        let (title, is_pinned) = (panel.spec.title, panel.is_pinned);
        c.echo(format!("{title} {}", if is_pinned { "pinned" } else { "unpinned" }));
        c.editor.remember_pinned();
        Ok(())
    }),
];

/// カーソルを、その番号の項目へ動かす。
fn go(c: &mut Context<'_>, index: usize) -> CommandResult {
    let buffer = c.editor.buffer();
    let line = buffer.listing.as_ref().and_then(|l| l.item(index)).map(|(line, _)| line);
    let at = line.map(|line| buffer.text().line_start(line));
    at.into_iter().for_each(|at| c.doc().set_cursor(at));
    Ok(())
}

fn run(c: &mut Context<'_>, name: &str) -> CommandResult {
    let spec = c.editor.catalog.get(name).ok_or("No such command")?;
    (spec.run)(c)
}

/// カーソルのある行のファイルかフォルダ。
pub(in crate::commands) fn path_here(editor: &Editor) -> Option<PathBuf> {
    match &editor.item_here()?.target {
        Target::File { path, .. } => Some(path.clone()),
        Target::Folder(path) => Some(path.clone()),
        Target::Git { root, item: GitItem::File { commit: None, path, .. } } => Some(root.join(path)),
        Target::Git { root, item: GitItem::Repository } => Some(root.clone()),
        _ => None,
    }
}

/// 隠れていれば出して選び、出ていれば選び、選んでいれば隠す。
pub(in crate::commands) fn toggle(c: &mut Context<'_>, spec: &'static PanelSpec) -> CommandResult {
    let window = c.editor.features.panels.all.get(spec.name).and_then(|p| p.window);
    match window {
        Some(window) if window == c.editor.windows.focus() => c.editor.close_panel(),
        Some(window) => c.editor.windows.select(window),
        None => c.editor.open_panel(spec),
    }
    Ok(())
}

impl Panels {
    pub(crate) fn is_pinned(&self, window: WindowId) -> bool {
        self.at(window).is_some_and(|p| p.is_pinned)
    }

    /// 行を開けておくか。使う人が変えていなければ `standard`。
    pub(in crate::commands) fn is_open(&self, target: &Target, standard: bool) -> bool {
        self.folds.iter().find(|(t, _)| t == target).map_or(standard, |(_, is_open)| *is_open)
    }

    pub(in crate::commands) fn set_open(&mut self, target: Target, is_open: bool) {
        match self.folds.iter_mut().find(|(t, _)| *t == target) {
            Some((_, old)) if *old == is_open => return,
            Some((_, old)) => *old = is_open,
            None => self.folds.push((target, is_open)),
        }
        self.fold_version += 1;
    }

    /// 選んでいるサイドバーでも、次に作るときに行を合わせ直す。
    pub(in crate::commands) fn follow_again(&mut self, spec: &PanelSpec) {
        self.all.get_mut(spec.name).into_iter().for_each(|p| p.followed = None);
    }

    pub(crate) fn is_shown(&self, spec: &PanelSpec) -> bool {
        self.all.get(spec.name).is_some_and(|p| p.window.is_some())
    }

    fn at(&self, window: WindowId) -> Option<&Panel> {
        self.all.values().find(|p| p.window == Some(window))
    }

    fn at_mut(&mut self, window: WindowId) -> Option<&mut Panel> {
        self.all.values_mut().find(|p| p.window == Some(window))
    }
}

impl Editor {
    /// 出して選ぶ。もう出ていれば選ぶだけ。
    pub(in crate::commands) fn open_panel(&mut self, spec: &'static PanelSpec) {
        self.remember_point();
        let window = self.show_panel(spec);
        self.windows.select(window);
    }

    /// 出して、中身を作る。前に隠したときの行は忘れ、いつも先頭から選ぶ。
    fn show_panel(&mut self, spec: &'static PanelSpec) -> WindowId {
        if let Some(window) = self.features.panels.all.get(spec.name).and_then(|p| p.window) {
            return window;
        }
        let buffer = Buffer::panel(spec.title, self.env.line_ending);
        let buffer = self.buffers.add_hidden(buffer);
        let window = self.windows.dock(spec.edge, buffer, &self.buffers[buffer]);
        let panel = self.features.panels.all.entry(spec.name);
        let new = Panel { spec, buffer, window: None, stamp: None, followed: None, is_pinned: false };
        let panel = panel.or_insert(new);
        (panel.buffer, panel.window, panel.stamp, panel.followed) = (buffer, Some(window), None, None);
        window
    }

    fn hide_panel(&mut self, window: WindowId) {
        self.windows.undock(window);
        if let Some(panel) = self.features.panels.at_mut(window) {
            panel.window = None;
            let buffer = panel.buffer;
            self.remove_buffer(buffer);
        }
    }

    /// 選んでいるサイドバーから本文に戻る。留めていなければ隠す。
    ///
    /// `commits` でなければ、試しに見せていたものを元に戻す。
    pub(in crate::commands) fn leave_panel(&mut self, commits: bool) {
        let Some(window) = self.windows.focused_dock() else { return };
        if commits {
            self.features.panels.origin = None;
        } else {
            self.restore_origin();
        }
        if self.features.panels.at(window).is_some_and(|p| p.is_pinned) {
            self.windows.focus_target();
        } else {
            self.hide_panel(window);
        }
    }

    /// サイドバーを出したまま、本文に戻る。
    pub(in crate::commands) fn rest_panel(&mut self) {
        self.features.panels.origin = None;
        self.windows.focus_target();
    }

    /// 留めていても隠す。
    pub(in crate::commands) fn close_panel(&mut self) {
        if let Some(window) = self.windows.focused_dock() {
            self.restore_origin();
            self.hide_panel(window);
        }
    }

    /// 試しに見せる前の、本文のペインを控える。
    pub(crate) fn keep_origin(&mut self) {
        let origin = (self.windows.target(), self.windows.target_view().clone());
        self.features.panels.origin.get_or_insert(origin);
    }

    fn restore_origin(&mut self) {
        let Some((window, view)) = self.features.panels.origin.take() else { return };
        if let Some(buffer) = self.buffers.get(view.buffer) {
            self.windows.show(window, view.buffer, buffer);
            if let Some(shown) = self.windows.view_mut(window) {
                *shown = view;
                shown.catch_up(buffer);
            }
        }
    }

    /// 選んでいる行を開けるか閉じる。
    pub(in crate::commands) fn toggle_fold(&mut self) {
        let Some(item) = self.item_here() else { return };
        if let Some(is_open) = item.is_open() {
            let target = item.target.clone();
            self.features.panels.set_open(target, !is_open);
        }
    }

    /// サイドバーの行を、本文で今いる所に合わせる。選んでいるサイドバーは、出したときにだけ合わせる。
    fn follow_text(&mut self, spec: &'static PanelSpec) {
        let Some(panel) = self.features.panels.all.get(spec.name) else { return };
        let Some(window) = panel.window.filter(|w| *w != self.windows.focus() || panel.followed.is_none())
        else {
            return;
        };
        let Some(buffer) = self.buffers.get(panel.buffer) else { return };
        let Some(listing) = &buffer.listing else { return };
        let found = (spec.follow)(self, listing).and_then(|index| listing.get(index));
        let Some((line, target)) = found.filter(|(_, target)| panel.followed.as_ref() != Some(target)) else {
            return;
        };
        let (at, target) = (buffer.text().line_start(line), target.clone());
        self.windows.view_mut(window).into_iter().for_each(|view| view.cursor = at);
        self.display.reveals.push(window);
        self.features
            .panels
            .all
            .get_mut(spec.name)
            .into_iter()
            .for_each(|p| p.followed = Some(target.clone()));
    }

    /// 出ているサイドバーの中身を、今の状態に合わせる。
    pub(crate) fn refresh_panels(&mut self) {
        if self.windows.focused_dock().is_none() {
            // 本文を触った。試しに見せていたものは、そのまま使う
            self.features.panels.origin = None;
        }
        for spec in PANELS {
            let panel = self.features.panels.all.get(spec.name);
            let Some((window, buffer, old)) =
                panel.and_then(|p| Some((p.window?, p.buffer, p.stamp.clone())))
            else {
                continue;
            };
            let mut stamp = (spec.stamp)(self);
            stamp.push(self.features.panels.fold_version);
            if old.as_ref() != Some(&stamp) {
                let page = (spec.build)(self);
                self.refill(window, buffer, page, spec.layer.unwrap_or(LAYER));
                if let Some(panel) = self.features.panels.all.get_mut(spec.name) {
                    panel.stamp = Some(stamp);
                }
            }
            self.follow_text(spec);
        }
    }

    /// 中身を入れ替える。選んでいた行も、上端に見えていた行も、行き先で見つけ直す。無ければ同じ番号の行。
    ///
    /// スクロールはしない。カーソルから離れた所を読んでいるかもしれない。
    fn refill(&mut self, window: WindowId, id: BufferId, page: Page, layer: Layer) {
        let (Some(buffer), Some(view)) = (self.buffers.get_mut(id), self.windows.view_mut(window)) else {
            return;
        };
        let line = |at| buffer.text().line_of(at);
        let target =
            |line| buffer.listing.as_ref().and_then(|l| l.get(l.at_line(line)?)).map(|(_, t)| t.clone());
        let old = [view.cursor, view.top.at].map(|at| (line(at), target(line(at))));
        // 先頭が見えていたなら、増えた分も見せる
        let is_at_top = view.top.at == 0;
        buffer.fill(page, layer);
        let text = buffer.text();
        let [cursor, top] = old.map(|(line, target)| {
            let same = target.and_then(|t| buffer.listing.as_ref()?.line_of(&t));
            text.line_start(same.unwrap_or(line).min(text.line_count() - 1))
        });
        view.catch_up(buffer);
        (view.cursor, view.top.at) = (cursor, if is_at_top { 0 } else { top });
    }

    fn remember_pinned(&mut self) {
        let pinned = self.features.panels.all.values().filter(|p| p.is_pinned).map(|p| p.spec.name);
        let pinned: Vec<_> = pinned.collect();
        self.remember_state(PINNED, json!(pinned));
    }

    /// 前に留めたサイドバーを出す。
    pub(crate) fn restore_panels(&mut self, state: &serde_json::Map<String, Value>) {
        let widths = state.get(WIDTHS).and_then(Value::as_array).into_iter().flatten();
        for (edge, width) in [Edge::Left, Edge::Right].into_iter().zip(widths) {
            width.as_f64().into_iter().for_each(|w| self.windows.set_dock_share(edge, w as f32));
        }
        let names: Vec<_> = state.get(PINNED).and_then(Value::as_array).into_iter().flatten().collect();
        for spec in PANELS.iter().filter(|s| names.iter().any(|n| *n == s.name)) {
            self.show_panel(spec);
            self.features.panels.all.get_mut(spec.name).into_iter().for_each(|p| p.is_pinned = true);
        }
    }
}
