//! ペインと、それぞれが見ているバッファ。形は `Layout` が持つ。
//!
//! 本文のペインは `layout` に、サイドバーのペインは左右の `docks` に並ぶ。選ぶ道は 2 つだけで、
//! `focus()` は打鍵を受けるペイン (サイドバーのこともある)、`target()` は最後に選んだ本文のペイン。
//! 分割、巡回、winner は本文のペインだけを見る。

use std::collections::BTreeMap;

use constants::display::{DOCK_SHARE_RANGE, DOCK_SHARES, WINNER_RING_MAX};

use crate::model::buffer::{Buffer, BufferId};
use crate::model::buffers::Buffers;
use crate::model::revision::Revision;
use crate::model::view::View;
use crate::window::layout::{Axis, Layout, Rearrange, Rect, Weight, WindowId};

#[derive(Debug)]
struct Window {
    shown: BufferId,
    /// このペインで見たことのあるバッファごとの位置。
    views: BTreeMap<BufferId, View>,
}

/// 画面の構成の写し (winner の履歴)。
#[derive(Clone, Debug)]
pub(crate) struct Configuration {
    pub layout: Layout,
    pub target: WindowId,
    pub shown: Vec<(WindowId, View)>,
}

impl Configuration {
    fn buffers(&self) -> impl Iterator<Item = (WindowId, BufferId)> {
        self.shown.iter().map(|(w, v)| (*w, v.buffer))
    }

    /// 戻したときのカーソルを決める。
    pub fn place_cursor(&mut self, buffer: BufferId, at: usize) {
        let views = self.shown.iter_mut().map(|(_, view)| view);
        views.filter(|v| v.buffer == buffer).for_each(|view| view.cursor = at);
    }

    /// 戻すときまで放っておくと、編集の記録が先に捨てられる。
    pub fn catch_up(&mut self, buffers: &Buffers) {
        for (_, view) in &mut self.shown {
            buffers.get(view.buffer).into_iter().for_each(|b| view.catch_up(b));
        }
    }

    fn same_shape(&self, other: &Self) -> bool {
        self.layout.same_shape(&other.layout) && self.buffers().eq(other.buffers())
    }
}

/// サイドバーを並べる側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
}

/// 片側に縦に並ぶサイドバー。
#[derive(Debug)]
struct Dock {
    layout: Option<Layout>,
    /// 全体に対する幅の割合。
    share: f32,
}

/// 引いて動かせる境目の名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BorderId {
    /// サイドバーと本文の間。
    Dock(Edge),
    /// ペインの間。道は、分割をたどる番号。
    Split { edge: Option<Edge>, path: Vec<usize> },
}

/// 引いて動かせる境目。`rect` は幅の無い線。
#[derive(Clone, Debug, PartialEq)]
pub struct Border {
    pub id: BorderId,
    /// 並んでいる向き。`Row` なら横に動く。
    pub axis: Axis,
    pub rect: Rect,
}

/// 画面の分け方。
struct Regions {
    docks: [Option<Rect>; 2],
    /// 本文の上の帯。
    header: Rect,
    text: Rect,
}

#[derive(Debug)]
pub struct Windows {
    layout: Layout,
    target: WindowId,
    docks: [Dock; 2],
    /// 打鍵を受けるサイドバー。無ければ `target`。
    focused_dock: Option<WindowId>,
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
            target: window,
            docks: DOCK_SHARES.map(|share| Dock { layout: None, share }),
            focused_dock: None,
            windows: [(window, Window { shown: id, views: [(id, view)].into() })].into(),
            next_id: 1,
            past: Vec::new(),
            future: Vec::new(),
        }
    }

    /// 打鍵を受けるペイン。サイドバーのこともある。
    pub fn focus(&self) -> WindowId {
        self.focused_dock.unwrap_or(self.target)
    }

    /// 最後に選んだ本文のペイン。
    pub fn target(&self) -> WindowId {
        self.target
    }

    /// 打鍵を受けているサイドバー。
    pub(crate) fn focused_dock(&self) -> Option<WindowId> {
        self.focused_dock
    }

    /// サイドバーを選んでいれば、本文に戻る。
    pub(crate) fn focus_target(&mut self) {
        self.focused_dock = None;
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// 本文のペイン。
    pub fn ids(&self) -> Vec<WindowId> {
        self.layout.windows()
    }

    /// サイドバーは上から下まで、帯は本文の上だけにかかる。
    fn regions(&self, area: Rect, header: f32) -> Regions {
        let width = |dock: &Dock| if dock.layout.is_some() { area.width * dock.share } else { 0. };
        let [left, right] = [width(&self.docks[0]), width(&self.docks[1])];
        let dock = |x, width| (width > 0.).then_some(Rect { x, width, ..area });
        let middle = Rect { x: area.x + left, width: area.width - left - right, ..area };
        Regions {
            docks: [dock(area.x, left), dock(area.x + area.width - right, right)],
            header: Rect { height: header, ..middle },
            text: Rect { y: middle.y + header, height: middle.height - header, ..middle },
        }
    }

    /// 本文の上の帯。
    pub(crate) fn header(&self, area: Rect, height: f32) -> Rect {
        self.regions(area, height).header
    }

    /// サイドバーも含めた配置。左、右、本文の順。`header` は、本文の上に空ける高さ。
    pub fn rects(&self, area: Rect, header: f32) -> Vec<(WindowId, Rect)> {
        let regions = self.regions(area, header);
        let docks = self.docks.iter().zip(regions.docks);
        let docks = docks.filter_map(|(dock, area)| Some(dock.layout.as_ref()?.rects(area?)));
        docks.flatten().chain(self.layout.rects(regions.text)).collect()
    }

    /// 引いて動かせる境目。
    pub(crate) fn borders(&self, area: Rect, header: f32) -> Vec<Border> {
        let regions = self.regions(area, header);
        let mut all = Vec::new();
        let mut inside = |edge, layout: &Layout, area| {
            let lines = layout.borders(area).into_iter();
            all.extend(lines.map(|(path, axis, rect)| Border {
                id: BorderId::Split { edge, path },
                axis,
                rect,
            }));
        };
        let mut sides = Vec::new();
        for ((dock, edge), area) in self.docks.iter().zip([Edge::Left, Edge::Right]).zip(regions.docks) {
            let (Some(layout), Some(area)) = (&dock.layout, area) else { continue };
            let x = if edge == Edge::Left { area.x + area.width } else { area.x };
            sides.push(Border {
                id: BorderId::Dock(edge),
                axis: Axis::Row,
                rect: Rect { x, width: 0., ..area },
            });
            inside(Some(edge), layout, area);
        }
        inside(None, &self.layout, regions.text);
        sides.extend(all);
        sides
    }

    /// 境目を `at` へ動かす。`None` なら標準の大きさに戻す。
    pub(crate) fn move_border(&mut self, id: &BorderId, area: Rect, header: f32, at: Option<f32>) {
        let regions = self.regions(area, header);
        match id {
            BorderId::Dock(edge) => {
                let share = at.map(|at| match edge {
                    Edge::Left => (at - area.x) / area.width,
                    Edge::Right => (area.x + area.width - at) / area.width,
                });
                self.set_dock_share(*edge, share.unwrap_or(DOCK_SHARES[*edge as usize]));
            }
            BorderId::Split { edge: Some(edge), path } => {
                let dock = &mut self.docks[*edge as usize].layout;
                if let (Some(layout), Some(area)) = (dock.as_mut(), regions.docks[*edge as usize]) {
                    *layout = layout.with_border(path, area, at);
                }
            }
            BorderId::Split { edge: None, path } => {
                self.layout = self.layout.with_border(path, regions.text, at);
            }
        }
    }

    pub(crate) fn dock_shares(&self) -> [f32; 2] {
        [self.docks[0].share, self.docks[1].share]
    }

    pub(crate) fn set_dock_share(&mut self, edge: Edge, share: f32) {
        let (least, most) = DOCK_SHARE_RANGE;
        // 最小にしたウィンドウには幅が無く、割合が決まらない
        if share.is_finite() {
            self.docks[edge as usize].share = share.clamp(least, most);
        }
    }

    /// サイドバーのペインを、いちばん下に出す。`share` は、ほかのペインと比べた高さ。まだ選ばない。
    pub(crate) fn dock(&mut self, edge: Edge, id: BufferId, buffer: &Buffer, share: f32) -> WindowId {
        let new = self.open(View::new(id, buffer));
        let dock = &mut self.docks[edge as usize].layout;
        let new_one = Layout { weight: Weight::new(share), ..Layout::window(new) };
        *dock = Some(match dock.take() {
            Some(layout) => layout.append(Axis::Column, new_one),
            None => new_one,
        });
        new
    }

    /// サイドバーを片付ける。選んでいれば本文に戻る。
    pub(crate) fn undock(&mut self, id: WindowId) {
        for dock in &mut self.docks {
            dock.layout = dock.layout.take().and_then(|l| l.remove(id));
        }
        self.focused_dock.take_if(|w| *w == id);
        self.windows.remove(&id);
    }

    /// まだ使っていない番号。
    pub(crate) fn new_id(&mut self) -> WindowId {
        let new = WindowId(self.next_id);
        self.next_id += 1;
        new
    }

    fn open(&mut self, view: View) -> WindowId {
        let new = self.new_id();
        self.windows.insert(new, Window { shown: view.buffer, views: [(view.buffer, view)].into() });
        new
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

    /// 前に見せたバッファのビュー。今は別のものを見せていてもよい。
    pub(crate) fn view_of(&mut self, id: WindowId, buffer: BufferId) -> Option<&mut View> {
        self.windows.get_mut(&id)?.views.get_mut(&buffer)
    }

    #[expect(clippy::expect_used, reason = "活きたペインは必ず 1 つあり、必ず何かを表示している")]
    pub fn focused_view(&self) -> &View {
        self.view(self.focus()).expect("focused window")
    }

    #[expect(clippy::expect_used, reason = "同上")]
    pub(crate) fn focused_view_mut(&mut self) -> &mut View {
        self.view_mut(self.focus()).expect("focused window")
    }

    #[expect(clippy::expect_used, reason = "同上")]
    pub(crate) fn target_view(&self) -> &View {
        self.view(self.target).expect("text window")
    }

    pub(crate) fn select(&mut self, id: WindowId) {
        if self.ids().contains(&id) {
            (self.target, self.focused_dock) = (id, None);
        } else if self.windows.contains_key(&id) {
            self.focused_dock = Some(id);
        }
    }

    /// 巡る順で `steps` だけ先のペイン。1 つしか無ければ自分自身。サイドバーからは本文に戻る。
    pub(crate) fn neighbor(&self, steps: i64) -> WindowId {
        if self.focused_dock.is_some() {
            return self.target;
        }
        self.next_to_target(steps)
    }

    /// 巡る順で、本文のペインから `steps` だけ先の本文のペイン。
    fn next_to_target(&self, steps: i64) -> WindowId {
        let ids = self.ids();
        let at = ids.iter().position(|w| *w == self.target).unwrap_or(0) as i64;
        ids[(at + steps).rem_euclid(ids.len() as i64) as usize]
    }

    /// ペインにバッファを表示する。前に見ていた位置があれば戻る。
    pub(crate) fn show(&mut self, window: WindowId, id: BufferId, buffer: &Buffer) {
        if let Some(w) = self.windows.get_mut(&window) {
            w.shown = id;
            w.views.entry(id).or_insert_with(|| View::new(id, buffer)).catch_up(buffer);
        }
    }

    /// 見えているもののうち、画面の上端をまだ決めていないもの。もう 1 度は答えない。
    pub(crate) fn take_unplaced(&mut self) -> Vec<WindowId> {
        let mut ids = self.ids();
        ids.retain(|id| self.view_mut(*id).is_some_and(|view| std::mem::take(&mut view.is_unplaced)));
        ids
    }

    /// バッファを見る位置を、すべて始めからにする。読むのを待っていたペインは、行くはずの所から。見せているペインを返す。
    pub(crate) fn restart(&mut self, id: BufferId, buffer: &Buffer) -> Vec<WindowId> {
        let mut shown = Vec::new();
        for (window, w) in &mut self.windows {
            if let Some(view) = w.views.get_mut(&id) {
                let landing = view.landing;
                *view = View::new(id, buffer);
                view.landing = landing;
                view.catch_up(buffer);
                shown.extend((w.shown == id).then_some(*window));
            }
        }
        shown
    }

    /// バッファを見ているカーソルを、すべて `at` に置く。見せているペインを返す。
    pub(crate) fn place_cursors(&mut self, id: BufferId, buffer: &Buffer, at: usize) -> Vec<WindowId> {
        let mut shown = Vec::new();
        for (window, w) in &mut self.windows {
            if let Some(view) = w.views.get_mut(&id) {
                view.catch_up(buffer);
                view.cursor = at;
                shown.extend((w.shown == id).then_some(*window));
            }
        }
        shown
    }

    pub(crate) fn catch_up(&mut self, buffers: &Buffers) {
        for (id, view) in self.windows.values_mut().flat_map(|w| &mut w.views) {
            view.catch_up(&buffers[*id]);
        }
        self.past.iter_mut().chain(&mut self.future).for_each(|c| c.catch_up(buffers));
    }

    /// バッファの中のカーソル。選んでいるペインのものを先に見て、どのペインも覚えていなければ、最後に離れた所。
    pub(crate) fn cursor_in(&self, id: BufferId, buffer: &Buffer) -> usize {
        let mut views =
            self.windows.get(&self.target).into_iter().chain(self.windows.values()).map(|w| &w.views);
        views.find_map(|views| views.get(&id)).map_or(buffer.last_point, |view| view.cursor)
    }

    /// 読み直した本文にする。違う所だけを 1 回の編集として加えるので、undo で戻れ、見ている所も変わらない。
    pub(crate) fn reload(&mut self, id: BufferId, buffer: &mut Buffer, revision: Revision, encoding: String) {
        // undo で戻ったときのカーソル
        let cursor = self.cursor_in(id, buffer);
        let mut kept = Vec::new();
        for (window, view) in
            self.windows.iter_mut().filter_map(|(w, state)| Some((*w, state.views.get_mut(&id)?)))
        {
            view.catch_up(buffer);
            kept.extend(revision.place(view.cursor).map(|at| (window, at)));
        }
        buffer.reload(revision, encoding, cursor);
        for view in self.windows.values_mut().filter_map(|w| w.views.get_mut(&id)) {
            view.catch_up(buffer);
        }
        for (window, at) in kept {
            self.view_of(window, id).into_iter().for_each(|view| view.cursor = at);
        }
    }

    pub(crate) fn split(&mut self, axis: Axis) -> WindowId {
        let new = self.open(self.target_view().unselected());
        self.layout = self.layout.split(self.target, axis, new);
        new
    }

    /// 最後の 1 つは消せない。選んでいたペインを消したら、巡る順で次のペインへ移る。
    pub(crate) fn delete(&mut self, id: WindowId) -> bool {
        let Some(layout) = self.layout.remove(id) else { return false };
        if self.target == id {
            self.target = self.next_to_target(1);
        }
        self.layout = layout;
        self.windows.remove(&id);
        true
    }

    pub(crate) fn delete_others(&mut self) {
        let gone: Vec<_> = self.ids().into_iter().filter(|id| *id != self.target).collect();
        self.layout = Layout::window(self.target);
        self.windows.retain(|id, _| !gone.contains(id));
    }

    pub(crate) fn resize(&mut self, axis: Axis, delta: f32) -> bool {
        let resized = self.layout.resize(self.target, axis, delta);
        let changed = resized.is_some();
        self.layout = resized.unwrap_or_else(|| self.layout.clone());
        changed
    }

    pub(crate) fn balance(&mut self) {
        self.layout = self.layout.balanced();
    }

    pub(crate) fn rearrange(&mut self, rule: Rearrange) -> bool {
        self.layout = self.layout.rearranged(rule);
        self.ids().len() > 1
    }

    /// 見ているバッファを、形はそのままで隣のペインへずらす。選んでいるペインもバッファに付いて行く。
    pub(crate) fn rotate(&mut self, steps: i64) -> bool {
        let ids = self.ids();
        let to = |i: usize| ids[(i as i64 + steps).rem_euclid(ids.len() as i64) as usize];
        let old = std::mem::take(&mut self.windows);
        let place = |id: &WindowId| ids.iter().position(|w| w == id).map_or(*id, to);
        self.windows = old.into_iter().map(|(id, window)| (place(&id), window)).collect();
        self.target = place(&self.target);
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
        let shown = self.ids().into_iter().filter_map(|id| Some((id, self.view(id)?.bare()))).collect();
        Configuration { layout: self.layout.clone(), target: self.target, shown }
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
        let gone = self.ids().into_iter().filter(|id| target.shown.iter().all(|(w, _)| w != id));
        gone.collect::<Vec<_>>().iter().for_each(|id| drop(self.windows.remove(id)));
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
        (self.target, self.focused_dock) = (target.target, None);
    }
}
