//! サイドバーを出す、選ぶ、隠す。何を見せるかは知らない。
//!
//! 一覧なら、中身は [`Page`] で、行ごとの行き先を持つ。元の状態の版が変わったときだけ作り直し、
//! 選んでいた行は行き先で見つけ直す。ほかに、使う人が書き込むような、中身を持ち続けるものもある。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::INTERNAL;
use crate::commands::lists::listing::here;
use crate::commands::panels::PANELS;
use crate::editor::Editor;
use crate::event::{Reply, Task};
use crate::model::buffer::{Buffer, BufferId};
use crate::model::layer::Layer;
use crate::model::listing::{Listing, Page, Target};
use crate::model::view::View;
use crate::window::layout::WindowId;
use crate::window::windows::Edge;

/// どのサイドバーでも使うキー。
pub(crate) const LAYER: Layer = Layer("panel");

/// 出しておくものを覚える名前。
const PINNED: &str = "pinnedPanels";

/// 左右の幅を覚える名前。
pub(crate) const WIDTHS: &str = "panelWidths";

#[derive(Debug)]
pub(crate) struct PanelSpec {
    /// 書き残す名前。
    pub name: &'static str,
    pub title: &'static str,
    pub edge: Edge,
    pub body: Body,
}

#[derive(Debug)]
pub(crate) enum Body {
    List(ListSpec),
    /// 上から並べるバッファと、その高さの比。隠しても残す。選ぶと、いちばん下のものに入る。
    Kept(fn(&mut Editor) -> Vec<(BufferId, f32)>),
}

#[derive(Debug)]
pub(crate) struct ListSpec {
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
    /// 上から並ぶペインと、そのバッファ。隠れていれば空。
    panes: Vec<(WindowId, BufferId)>,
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
            None => return c.call("listing-display"),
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
        let path = c.subject.as_ref().and_then(Target::path).ok_or("No file here")?;
        c.editor.reveal(path);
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

/// 隠れていれば出して選び、出ていれば選び、選んでいれば隠す。
pub(in crate::commands) fn toggle(c: &mut Context<'_>, spec: &'static PanelSpec) -> CommandResult {
    let (panels, focus) = (&c.editor.features.panels, c.editor.windows.focus());
    if panels.at(focus).is_some_and(|p| p.spec.name == spec.name) {
        c.editor.close_panel();
    } else {
        c.editor.open_panel(spec);
    }
    Ok(())
}

impl Editor {
    /// サイドバーを出したままにするか。サイドバーのいちばん上のペインでなければ `None`。
    pub(crate) fn panel_pin(&self, window: WindowId) -> Option<bool> {
        self.features.panels.pin(window)
    }

    /// バッファを見せているサイドバーのペイン。
    pub(crate) fn panel_showing(&self, buffer: BufferId) -> Option<WindowId> {
        self.features.panels.pane_of(buffer)
    }
}

impl Panels {
    /// 出したままにするか。サイドバーのいちばん上のペインでなければ `None`。
    fn pin(&self, window: WindowId) -> Option<bool> {
        let panel = self.at(window)?;
        panel.panes.first().is_some_and(|(w, _)| *w == window).then_some(panel.is_pinned)
    }

    fn pane_of(&self, buffer: BufferId) -> Option<WindowId> {
        self.all.values().flat_map(|p| &p.panes).find(|(_, b)| *b == buffer).map(|(window, _)| *window)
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

    /// 無くなったバッファの行の、開け閉めを忘れる。
    pub(in crate::commands) fn forget(&mut self, id: BufferId) {
        self.folds.retain(|(target, _)| target.buffer() != Some(id));
    }

    /// 選んでいるサイドバーでも、次に作るときに行を合わせ直す。
    pub(in crate::commands) fn follow_again(&mut self, spec: &PanelSpec) {
        self.all.get_mut(spec.name).into_iter().for_each(|p| p.followed = None);
    }

    pub(crate) fn is_shown(&self, spec: &PanelSpec) -> bool {
        self.all.get(spec.name).is_some_and(|p| !p.panes.is_empty())
    }

    /// 今、`window` に出ているか。閉じて出し直したものは、別のペイン。
    pub(super) fn is_in(&self, spec: &PanelSpec, window: WindowId) -> bool {
        self.all.get(spec.name).is_some_and(|p| p.panes.iter().any(|(shown, _)| *shown == window))
    }

    fn at(&self, window: WindowId) -> Option<&Panel> {
        self.all.values().find(|p| p.panes.iter().any(|(w, _)| *w == window))
    }

    fn at_mut(&mut self, window: WindowId) -> Option<&mut Panel> {
        self.all.values_mut().find(|p| p.panes.iter().any(|(w, _)| *w == window))
    }
}

impl Editor {
    /// OS のファイルの一覧で見せる。
    pub(in crate::commands) fn reveal(&mut self, path: PathBuf) {
        self.start(Task::Reveal(path), None, |e, answer, _| {
            if let Reply::Done(Err(reason)) = answer.reply {
                e.echo(reason);
            }
        });
    }

    /// 出して選ぶ。もう出ていれば選ぶだけ。
    pub(in crate::commands) fn open_panel(&mut self, spec: &'static PanelSpec) {
        self.remember_point();
        let window = self.show_panel(spec);
        self.windows.select(window);
    }

    /// 出して、選ぶときに入るペインを返す。一覧は、前に隠したときの行を忘れ、いつも先頭から選ぶ。
    fn show_panel(&mut self, spec: &'static PanelSpec) -> WindowId {
        let shown = self.features.panels.all.get(spec.name).and_then(|p| p.panes.last());
        if let Some((window, _)) = shown {
            return *window;
        }
        let buffers = match spec.body {
            Body::List(_) => {
                let buffer = Buffer::panel(spec.title, self.env.line_ending);
                vec![(self.buffers.add_hidden(buffer), 1.)]
            }
            Body::Kept(open) => open(self),
        };
        let mut panes = Vec::new();
        for (buffer, share) in buffers {
            panes.push((self.windows.dock(spec.edge, buffer, &self.buffers[buffer], share), buffer));
        }
        // 持ち続けているものは、隠したときのカーソルの所から見せる
        self.display.reveals.extend(panes.iter().map(|(window, _)| *window));
        let last = panes.last().map_or(self.windows.target(), |(window, _)| *window);
        let new = Panel { spec, panes: Vec::new(), stamp: None, followed: None, is_pinned: false };
        let panel = self.features.panels.all.entry(spec.name).or_insert(new);
        (panel.panes, panel.stamp, panel.followed) = (panes, None, None);
        last
    }

    /// 出ていれば、何を見せるかを尋ね直す。幅も、留めてあることも、選んでいるペインも、そのまま。
    pub(in crate::commands) fn reseat_panel(&mut self, spec: &'static PanelSpec) {
        let Body::Kept(open) = spec.body else { return };
        if !self.features.panels.is_shown(spec) {
            return;
        }
        let new = open(self);
        let Some(panel) = self.features.panels.all.get_mut(spec.name) else { return };
        for ((window, shown), (new, _)) in panel.panes.iter_mut().zip(new) {
            let old = std::mem::replace(shown, new);
            if old == new {
                continue;
            }
            let cursor = self.windows.view(*window).map(|view| view.cursor);
            if let Some((buffer, cursor)) = self.buffers.get_mut(old).zip(cursor) {
                buffer.last_point = cursor;
            }
            let buffer = &self.buffers[new];
            self.windows.show(*window, new, buffer);
            self.windows.view_mut(*window).into_iter().for_each(|view| view.cursor = buffer.last_point);
            self.display.reveals.push(*window);
        }
    }

    fn hide_panel(&mut self, window: WindowId) {
        let Some(panel) = self.features.panels.at_mut(window) else { return };
        let (panes, is_list) = (std::mem::take(&mut panel.panes), matches!(panel.spec.body, Body::List(_)));
        for (window, id) in panes {
            let cursor = self.windows.view(window).map(|view| view.cursor);
            self.windows.undock(window);
            if is_list {
                self.remove_buffer(id);
            } else if let (Some(buffer), Some(cursor)) = (self.buffers.get_mut(id), cursor) {
                buffer.last_point = cursor;
            }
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
            if let Target::Folder(dir) = &target {
                self.features.tree.touched(dir);
            }
            self.features.panels.set_open(target, !is_open);
        }
    }

    /// サイドバーの行を、本文で今いる所に合わせる。選んでいるサイドバーは、出したときにだけ合わせる。
    fn follow_text(&mut self, spec: &'static PanelSpec, list: &ListSpec) {
        let Some(panel) = self.features.panels.all.get(spec.name) else { return };
        let Some(&(window, id)) = panel.panes.first() else { return };
        if window == self.windows.focus() && panel.followed.is_some() {
            return;
        }
        let Some(buffer) = self.buffers.get(id) else { return };
        let Some(listing) = &buffer.listing else { return };
        let found = (list.follow)(self, listing).and_then(|index| listing.get(index));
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
            let Body::List(list) = &spec.body else { continue };
            let panel = self.features.panels.all.get(spec.name);
            let Some((&(window, buffer), old)) =
                panel.and_then(|p| Some((p.panes.first()?, p.stamp.clone())))
            else {
                continue;
            };
            let mut stamp = (list.stamp)(self);
            stamp.push(self.features.panels.fold_version);
            if old.as_ref() != Some(&stamp) {
                let page = (list.build)(self);
                self.refill(window, buffer, page, list.layer.unwrap_or(LAYER));
                if let Some(panel) = self.features.panels.all.get_mut(spec.name) {
                    panel.stamp = Some(stamp);
                }
            }
            self.follow_text(spec, list);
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
