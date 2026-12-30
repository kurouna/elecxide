//! 元の本文に付いて行くこと。読み直しと、同じ所を見せること。

use std::collections::BTreeMap;
use std::ops::Range;

use constants::preview::{COPIED_SECONDS, MAX_BYTES};
use document::Format;

use super::{ACTIONS, LAYER};
use crate::display::{self, Rows};
use crate::editor::Editor;
use crate::event::{Reply, Request, Task};
use crate::model::buffer::{Buffer, BufferId};
use crate::outside::host::Host;
use crate::outside::jobs::Answer;
use crate::window::layout::WindowId;

#[derive(Debug, Default)]
pub(crate) struct Previews {
    /// プレビューのバッファで引く。
    shown: BTreeMap<BufferId, Preview>,
    /// 写したばかりのコードと、その印を消す時計。
    copied: Option<(BufferId, usize, Request)>,
}

#[derive(Debug)]
struct Preview {
    source: BufferId,
    format: Format,
    /// 今見せている、元の本文の版。
    drawn: Option<u64>,
    running: Option<(Request, u64)>,
    place: Follow,
}

/// 元のどこを見せるか。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Follow {
    /// 元の上端がここと違えば、合わせる。
    Seen(Scroll),
    /// 次に見せられるようになったら、1 度だけ合わせる。
    Next(Scroll),
    /// 元が見えていれば、合わせ直す。
    Stale,
}

/// 元の本文の上端の行と、終わりの 1 画面をどこまで進んだか (0〜1)。
type Scroll = (f64, f64);

impl Previews {
    pub fn forget(&mut self, id: BufferId) {
        self.release(id);
        self.shown.retain(|_, p| p.source != id);
    }

    /// プレビューでなくなったバッファから、手を離す。
    pub fn release(&mut self, id: BufferId) {
        self.shown.remove(&id);
        self.copied.take_if(|(buffer, ..)| *buffer == id);
    }

    pub(super) fn source_of(&self, id: BufferId) -> Option<BufferId> {
        self.shown.get(&id).map(|p| p.source)
    }
}

/// 終わりの 1 画面のどこまで来たか。1 画面に収まる本文では 0。
///
/// 上端の行を合わせるだけでは、元が終わりまで来ても、プレビューの最後の 1 画面が見えない。
fn scroll(rows: &Rows<'_>, position: f64) -> Scroll {
    let end = rows.position(&rows.bottom(0.));
    let page = (rows.len() - end).min(end);
    let progress = if page > 0. { (1. - (end - position) / page).clamp(0., 1.) } else { 0. };
    (position, progress)
}

impl Editor {
    /// 今のペインにプレビューを見せる。もうあれば、それを使う。
    pub(super) fn show_preview(&mut self, format: Format, host: &mut dyn Host) {
        let source = self.view().buffer;
        let window = self.windows.focus();
        let at = self.with_rows(window, host, |rows, view| scroll(rows, rows.position(&view.top)));
        let name = format!("*{}: {}*", label(format), self.buffer().name);
        let folder = self.buffer().dir().map(ToOwned::to_owned);
        let made =
            self.features.previews.shown.iter().find(|(_, p)| (p.source, p.format) == (source, format));
        let id = match made.map(|(id, _)| *id) {
            Some(id) => id,
            None => self.buffers.add(Buffer::listing("", self.env.line_ending)),
        };
        let name = self.buffers.unique_name(&name, Some(id));
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        (buffer.name, buffer.folder) = (name, folder);
        (buffer.layer, buffer.actions) = (Some(LAYER), ACTIONS);
        let new = Preview { source, format, drawn: None, running: None, place: Follow::Stale };
        let preview = self.features.previews.shown.entry(id).or_insert(new);
        preview.place = at.map_or(Follow::Stale, Follow::Next);
        self.show_buffer(id);
    }

    pub(crate) fn preview_label(&self, id: BufferId) -> Option<&'static str> {
        self.features.previews.shown.get(&id).map(|p| label(p.format))
    }

    /// 見えているプレビューの元が変わっていれば、読み直す。続けて打つ間は、前の返事が来てから次を頼む。
    pub(crate) fn keep_previews(&mut self) {
        let ids: Vec<_> = self.features.previews.shown.keys().copied().collect();
        for id in ids {
            let is_shown = !self.windows_of(id).is_empty();
            let Some(preview) = self.features.previews.shown.get_mut(&id).filter(|_| is_shown) else {
                continue;
            };
            let Some(source) = self.buffers.get(preview.source).filter(|b| !b.is_unread) else { continue };
            let seq = source.log().seq();
            if preview.running.is_some() || preview.drawn == Some(seq) {
                continue;
            }
            if source.text().len() > MAX_BYTES {
                preview.drawn = Some(seq);
                self.echo("Too large to preview");
                continue;
            }
            let task = Task::Typeset { text: source.text().clone(), format: preview.format };
            let request = self.start(task, Some(id), |e, answer, _| e.typeset(answer));
            let preview = self.features.previews.shown.get_mut(&id);
            preview.into_iter().for_each(|p| p.running = Some((request, seq)));
        }
    }

    fn typeset(&mut self, answer: Answer) {
        let Some(id) = answer.owner else { return };
        let Some(preview) = self.features.previews.shown.get_mut(&id) else { return };
        let Some((_, seq)) = preview.running.take_if(|(request, _)| *request == answer.request) else {
            return;
        };
        let Reply::Typeset(sheet) = answer.reply else { return };
        preview.drawn = Some(seq);
        if let Follow::Seen(_) = preview.place {
            preview.place = Follow::Stale;
        }
        // 並びが変わったので、番号で覚えたものは当てにならない
        self.features.previews.copied.take_if(|(buffer, ..)| *buffer == id);
        if let Some(buffer) = self.buffers.get_mut(id) {
            buffer.show_sheet(sheet);
        }
        self.follow_edits();
    }

    fn windows_of(&self, id: BufferId) -> Vec<WindowId> {
        let shows = |w: &WindowId| self.windows.view(*w).is_some_and(|v| v.buffer == id);
        self.windows.ids().into_iter().filter(shows).collect()
    }

    /// 元の上端が動いていれば、プレビューをその所まで送る。プレビューを送っても、元は動かさない。
    pub(crate) fn align_previews(&mut self, host: &mut dyn Host) {
        let ids: Vec<_> =
            self.features.previews.shown.iter().map(|(id, p)| (*id, p.source, p.place)).collect();
        for (id, source, place) in ids {
            let windows = self.windows_of(id);
            // まだ中身の来ていないものは、来てから合わせる
            if windows.is_empty() || self.buffers.get(id).is_none_or(|b| b.form().is_none()) {
                continue;
            }
            let sources = self.windows_of(source);
            let focus = self.windows.focus();
            let leader = sources.iter().copied().find(|w| *w == focus).or(sources.first().copied());
            let now = leader.and_then(|window| {
                self.with_rows(window, host, |rows, view| scroll(rows, rows.position(&view.top)))
            });
            let (to, next) = match (place, now) {
                (Follow::Seen(last), Some(now)) if last != now => (now, Follow::Seen(now)),
                (Follow::Stale, Some(now)) => (now, Follow::Seen(now)),
                (Follow::Next(at), now) => (at, now.map_or(Follow::Stale, Follow::Seen)),
                _ => continue,
            };
            windows.into_iter().for_each(|window| self.scroll_preview(window, id, to, host));
            let preview = self.features.previews.shown.get_mut(&id);
            preview.into_iter().for_each(|p| p.place = next);
        }
    }

    fn scroll_preview(&mut self, window: WindowId, id: BufferId, to: Scroll, host: &mut dyn Host) {
        let Some(form) = self.buffers.get(id).and_then(Buffer::form).cloned() else { return };
        let (line, progress) = to;
        let (before, after, share) = form.around(line);
        self.with_rows(window, host, |rows, view| {
            let last = rows.text.line_count() - 1;
            let index = |line: usize| rows.index_of(rows.text.line_start(line.min(last))) as f64;
            let top = index(before) + (index(after) - index(before)) * share;
            let end = rows.position(&rows.bottom(0.)).max(0.);
            let top = top.min(end);
            view.top = rows.at_position(top + (end - top) * progress);
            display::pull_cursor(rows, view);
            (view.goal, view.selecting) = (None, None);
        });
    }

    // --- コードを写す ---

    /// プレビューのコードを、見えているとおりに kill-ring とクリップボードへ入れる。
    ///
    /// ボタンを押したのだから、クリップボードと連動させない設定でも、クリップボードへ入れる。
    pub(crate) fn copy_code(&mut self, id: BufferId, code: usize, host: &mut dyn Host) {
        let Some(buffer) = self.buffers.get(id) else { return };
        let Some(lines) = buffer.form().and_then(|f| f.codes.get(code)).map(|c| c.lines.clone()) else {
            return;
        };
        let text = buffer.text();
        let range = text.line_start(lines.start)..text.line_range(lines.end - 1).end;
        let copied = text.slice(range).trim_end_matches('\n').to_owned();
        if copied.is_empty() {
            return;
        }
        host.set_clipboard(&copied);
        self.kill_ring.push(copied);
        if let Some((.., old)) = self.features.previews.copied.take() {
            self.cancel(old);
        }
        let request = self.wait(COPIED_SECONDS, |e, answer, _| {
            e.features.previews.copied.take_if(|(.., request)| *request == answer.request);
        });
        self.features.previews.copied = Some((id, code, request));
        self.echo("Copied");
    }

    pub(crate) fn is_copied(&self, id: BufferId, code: usize) -> bool {
        self.features.previews.copied.as_ref().is_some_and(|(b, c, _)| (*b, *c) == (id, code))
    }

    /// カーソルの所か、その後の最初のリンク。`steps` が負なら、前のもの。
    pub(super) fn link_from(&self, at: usize, steps: i64) -> Option<Range<usize>> {
        let links = &self.buffer().form()?.links;
        let found = if steps > 0 {
            links.iter().find(|(range, _)| range.start > at)
        } else {
            links.iter().rev().find(|(range, _)| range.start < at)
        };
        found.map(|(range, _)| range.clone())
    }
}

pub(super) fn label(format: Format) -> &'static str {
    match format {
        Format::Markdown => "Markdown Preview",
        Format::Text => "Text Preview",
    }
}
