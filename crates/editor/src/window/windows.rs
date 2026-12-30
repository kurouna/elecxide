//! ペインと、それぞれが見ているバッファ。形は `Layout` が持つ。

use std::collections::BTreeMap;

use constants::display::WINNER_RING_MAX;

use crate::model::buffer::{Buffer, BufferId};
use crate::model::buffers::Buffers;
use crate::model::view::View;
use crate::window::layout::{Axis, Layout, Rearrange, Rect, WindowId};

#[derive(Debug)]
struct Window {
    shown: BufferId,
    /// このペインで見たことのあるバッファごとの位置。
    views: BTreeMap<BufferId, View>,
}

/// 画面の構成の写し (winner の履歴)。
#[derive(Clone, Debug)]
pub(crate) struct Configuration {
    layout: Layout,
    active: WindowId,
    shown: Vec<(WindowId, View)>,
}

impl Configuration {
    fn buffers(&self) -> impl Iterator<Item = (WindowId, BufferId)> {
        self.shown.iter().map(|(w, v)| (*w, v.buffer))
    }

    fn same_shape(&self, other: &Self) -> bool {
        self.layout.same_shape(&other.layout) && self.buffers().eq(other.buffers())
    }
}

#[derive(Debug)]
pub struct Windows {
    layout: Layout,
    active: WindowId,
    windows: BTreeMap<WindowId, Window>,
    next_id: u32,
    past: Vec<Configuration>,
    future: Vec<Configuration>,
}

impl Windows {
    pub(crate) fn new(id: BufferId, buffer: &Buffer) -> Self {
        let window = WindowId(0);
        let view = View::new(id, buffer);
        Self {
            layout: Layout::window(window),
            active: window,
            windows: [(window, Window { shown: id, views: [(id, view)].into() })].into(),
            next_id: 1,
            past: Vec::new(),
            future: Vec::new(),
        }
    }

    pub fn active(&self) -> WindowId {
        self.active
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn ids(&self) -> Vec<WindowId> {
        self.layout.windows()
    }

    pub fn rects(&self, area: Rect) -> Vec<(WindowId, Rect)> {
        self.layout.rects(area)
    }

    /// いま表示しているビュー。
    pub fn view(&self, id: WindowId) -> Option<&View> {
        let window = self.windows.get(&id)?;
        window.views.get(&window.shown)
    }

    pub(crate) fn view_mut(&mut self, id: WindowId) -> Option<&mut View> {
        let window = self.windows.get_mut(&id)?;
        window.views.get_mut(&window.shown)
    }

    #[expect(clippy::expect_used, reason = "活きたペインは必ず 1 つあり、必ず何かを表示している")]
    pub fn active_view(&self) -> &View {
        self.view(self.active).expect("active window")
    }

    #[expect(clippy::expect_used, reason = "同上")]
    pub(crate) fn active_view_mut(&mut self) -> &mut View {
        self.view_mut(self.active).expect("active window")
    }

    pub(crate) fn select(&mut self, id: WindowId) {
        if self.windows.contains_key(&id) {
            self.active = id;
        }
    }

    /// 巡る順で `steps` だけ先のペイン。1 つしか無ければ自分自身。
    pub(crate) fn neighbor(&self, steps: i64) -> WindowId {
        let ids = self.ids();
        let at = ids.iter().position(|w| *w == self.active).unwrap_or(0) as i64;
        ids[(at + steps).rem_euclid(ids.len() as i64) as usize]
    }

    /// ペインにバッファを表示する。前に見ていた位置があれば戻る。
    pub(crate) fn show(&mut self, window: WindowId, id: BufferId, buffer: &Buffer) {
        if let Some(w) = self.windows.get_mut(&window) {
            w.shown = id;
            w.views.entry(id).or_insert_with(|| View::new(id, buffer)).catch_up(buffer);
        }
    }

    pub(crate) fn catch_up(&mut self, buffers: &Buffers) {
        for (id, view) in self.windows.values_mut().flat_map(|w| &mut w.views) {
            view.catch_up(&buffers[*id]);
        }
    }

    pub(crate) fn split(&mut self, axis: Axis) -> WindowId {
        let new = WindowId(self.next_id);
        self.next_id += 1;
        let view = self.active_view().unselected();
        self.layout = self.layout.split(self.active, axis, new);
        self.windows.insert(new, Window { shown: view.buffer, views: [(view.buffer, view)].into() });
        new
    }

    /// 最後の 1 つは消せない。選んでいたペインを消したら、巡る順で次のペインへ移る。
    pub(crate) fn delete(&mut self, id: WindowId) -> bool {
        let Some(layout) = self.layout.remove(id) else { return false };
        if self.active == id {
            self.active = self.neighbor(1);
        }
        self.layout = layout;
        self.windows.remove(&id);
        true
    }

    pub(crate) fn delete_others(&mut self) {
        self.layout = Layout::window(self.active);
        self.windows.retain(|id, _| *id == self.active);
    }

    pub(crate) fn resize(&mut self, axis: Axis, delta: f32) -> bool {
        let resized = self.layout.resize(self.active, axis, delta);
        let changed = resized.is_some();
        self.layout = resized.unwrap_or_else(|| self.layout.clone());
        changed
    }

    pub(crate) fn balance(&mut self) {
        self.layout = self.layout.balanced();
    }

    pub(crate) fn rearrange(&mut self, rule: Rearrange) -> bool {
        self.layout = self.layout.rearranged(rule);
        self.windows.len() > 1
    }

    /// 見ているバッファを、形はそのままで隣のペインへずらす。選んでいるペインもバッファに付いて行く。
    pub(crate) fn rotate(&mut self, steps: i64) -> bool {
        let ids = self.ids();
        let to = |i: usize| ids[(i as i64 + steps).rem_euclid(ids.len() as i64) as usize];
        let old = std::mem::take(&mut self.windows);
        let place = |id: &WindowId| ids.iter().position(|w| w == id).map_or(*id, to);
        self.windows = old.into_iter().map(|(id, window)| (place(&id), window)).collect();
        self.active = place(&self.active);
        ids.len() > 1
    }

    /// 消えたバッファを見ていたペインに、代わりを表示する。
    pub(crate) fn forget(&mut self, gone: BufferId, instead: BufferId, buffer: &Buffer) {
        for id in self.ids() {
            if self.view(id).is_some_and(|v| v.buffer == gone) {
                self.show(id, instead, buffer);
            }
        }
        self.windows.values_mut().for_each(|w| drop(w.views.remove(&gone)));
    }

    // --- 履歴 (winner) ---

    pub(crate) fn configuration(&self) -> Configuration {
        let shown = self.ids().into_iter().filter_map(|id| Some((id, self.view(id)?.clone()))).collect();
        Configuration { layout: self.layout.clone(), active: self.active, shown }
    }

    /// `before` から構成が変わっていれば履歴に積む。
    ///
    /// カーソルとペインの切り替えは変化と見なさない。形が前の記録と同じ (大きさだけの違い) なら積まないので、
    /// 続けて大きさを変えても、戻るのは変え始める前になる。
    pub(crate) fn record(&mut self, before: Configuration) {
        let now = self.configuration();
        if before.layout == now.layout && before.buffers().eq(now.buffers()) {
            return;
        }
        self.future.clear();
        if self.past.last().is_some_and(|last| last.same_shape(&before)) {
            return;
        }
        self.past.push(before);
        if self.past.len() > WINNER_RING_MAX {
            self.past.remove(0);
        }
    }

    /// 構成を 1 つ戻す (`back`)、またはやり直す。`resolve` は、消えたバッファに代わりを返す。
    pub(crate) fn step<'b>(
        &mut self,
        back: bool,
        resolve: impl Fn(BufferId) -> (BufferId, &'b Buffer),
    ) -> bool {
        let now = self.configuration();
        let (from, to) =
            if back { (&mut self.past, &mut self.future) } else { (&mut self.future, &mut self.past) };
        let Some(target) = from.pop() else { return false };
        to.push(now);
        self.restore(target, resolve);
        true
    }

    /// 写しの構成に戻す。
    pub(crate) fn restore<'b>(
        &mut self,
        target: Configuration,
        resolve: impl Fn(BufferId) -> (BufferId, &'b Buffer),
    ) {
        self.windows.retain(|id, _| target.shown.iter().any(|(w, _)| w == id));
        for (window, mut view) in target.shown {
            let (id, buffer) = resolve(view.buffer);
            if id == view.buffer {
                view.catch_up(buffer);
            } else {
                view = View::new(id, buffer);
            }
            let w =
                self.windows.entry(window).or_insert_with(|| Window { shown: id, views: BTreeMap::new() });
            w.shown = id;
            w.views.insert(id, view);
        }
        self.layout = target.layout;
        self.active = target.active;
    }
}
