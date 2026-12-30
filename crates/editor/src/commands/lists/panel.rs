//! サイドバーを出す、選ぶ、隠す。何の一覧かは知らない。
//!
//! 中身は [`Page`] で、行ごとの行き先を持つ。元の状態の版が変わったときだけ作り直し、
//! 選んでいた行は行き先で見つけ直す。

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::INTERNAL;
use crate::commands::lists::bookmark;
use crate::commands::text::kill;
use crate::commands::text::register;
use crate::editor::Editor;
use crate::input::keymap::Layer;
use crate::model::buffer::{Buffer, BufferId};
use crate::model::listing::Page;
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
const PANELS: &[&PanelSpec] = &[&bookmark::BOOKMARKS, &bookmark::RECENT, &kill::RING, &register::PANEL];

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
}

#[derive(Debug)]
struct Panel {
    spec: &'static PanelSpec,
    buffer: BufferId,
    /// 出ているなら、そのペイン。
    window: Option<WindowId>,
    /// 中身を作ったときの版。
    stamp: Option<Vec<u64>>,
    /// 確定しても、やめても、出したままにする。
    is_pinned: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Panels {
    all: BTreeMap<&'static str, Panel>,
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

/// 隠れていれば出して選び、出ていれば選び、選んでいれば隠す。
pub(in crate::commands) fn toggle(c: &mut Context<'_>, spec: &'static PanelSpec) -> CommandResult {
    let window = c.editor.features.panels.all.get(spec.name).and_then(|p| p.window);
    match window {
        Some(window) if window == c.editor.windows.focus() => c.editor.close_panel(),
        Some(window) => c.editor.windows.select(window),
        None => {
            c.editor.remember_point();
            let window = c.editor.show_panel(spec);
            c.editor.windows.select(window);
        }
    }
    Ok(())
}

impl Panels {
    pub(crate) fn is_pinned(&self, window: WindowId) -> bool {
        self.at(window).is_some_and(|p| p.is_pinned)
    }

    fn at(&self, window: WindowId) -> Option<&Panel> {
        self.all.values().find(|p| p.window == Some(window))
    }

    fn at_mut(&mut self, window: WindowId) -> Option<&mut Panel> {
        self.all.values_mut().find(|p| p.window == Some(window))
    }
}

impl Editor {
    /// 出して、中身を作る。前に隠したときの行は忘れ、いつも先頭から選ぶ。
    fn show_panel(&mut self, spec: &'static PanelSpec) -> WindowId {
        if let Some(window) = self.features.panels.all.get(spec.name).and_then(|p| p.window) {
            return window;
        }
        let buffer = Buffer::panel(spec.title, self.env.line_ending);
        let buffer = self.buffers.add_hidden(buffer);
        let window = self.windows.dock(spec.edge, buffer, &self.buffers[buffer]);
        let panel = self.features.panels.all.entry(spec.name);
        let new = Panel { spec, buffer, window: None, stamp: None, is_pinned: false };
        let panel = panel.or_insert(new);
        (panel.buffer, panel.window, panel.stamp) = (buffer, Some(window), None);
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
            let stamp = (spec.stamp)(self);
            if old.as_ref() == Some(&stamp) {
                continue;
            }
            let page = (spec.build)(self);
            self.refill(window, buffer, page, spec.layer.unwrap_or(LAYER));
            if let Some(panel) = self.features.panels.all.get_mut(spec.name) {
                panel.stamp = Some(stamp);
            }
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
