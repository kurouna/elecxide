//! 元の本文に付いて行くこと。読み直しと、同じ所を見せること。

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use constants::preview::{COPIED_SECONDS, MAX_BYTES};
use document::{Drawings, Format, Ink};
use serde_json::{Map, Value};
use settings::Settings;
use style::Part;

use super::{LAYER, actions};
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
    /// 名前を付けたときの、元の名前。
    source_name: String,
    format: Format,
    /// 今見せている、元の本文の版と、絵に関わるもの。
    drawn: Option<(u64, Looks)>,
    running: Option<Running>,
    drawings: Arc<Drawings>,
    place: Follow,
}

#[derive(Debug)]
struct Running {
    request: Request,
    seq: u64,
    looks: Looks,
    /// 途中の返事を見せた。残りは図だけなので、本文が変わればやめて、頼み直す。
    is_shown: bool,
}

/// 本文のほかに、絵を変えるもの。
#[derive(Clone, Debug, PartialEq)]
struct Looks {
    theme: String,
    colors: Map<String, Value>,
    font: String,
    size: usize,
    /// 画像を探し始めるフォルダ。
    dir: Option<PathBuf>,
}

impl Looks {
    fn is(&self, settings: &Settings, dir: Option<&Path>) -> bool {
        self.dir.as_deref() == dir
            && self.theme == settings.theme
            && self.colors == settings.colors
            && self.size == settings.font_size
            && self.font == font(settings)
    }

    fn of(settings: &Settings, dir: Option<&Path>) -> Self {
        Self {
            theme: settings.theme.clone(),
            colors: settings.colors.clone(),
            font: font(settings).into(),
            size: settings.font_size,
            dir: dir.map(ToOwned::to_owned),
        }
    }
}

/// 空なら、OS の標準の書体。
fn font(settings: &Settings) -> &str {
    settings.fonts.first().map_or("", String::as_str)
}

fn ink(settings: &Settings) -> Ink {
    let theme = settings.theme();
    Ink {
        background: theme.color(Part::Background),
        foreground: theme.color(Part::Foreground),
        is_dark: theme.is_dark(),
        font: font(settings).into(),
        size: settings.font_size as f32,
    }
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

    pub(super) fn format_of(&self, id: BufferId) -> Option<Format> {
        self.shown.get(&id).map(|p| p.format)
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
        let made =
            self.features.previews.shown.iter().find(|(_, p)| (p.source, p.format) == (source, format));
        let id = match made.map(|(id, _)| *id) {
            Some(id) => id,
            None => self.buffers.add(Buffer::listing("", self.env.line_ending)),
        };
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        (buffer.layer, buffer.actions) = (Some(LAYER), actions(format));
        let new = Preview {
            source,
            source_name: String::new(),
            format,
            drawn: None,
            running: None,
            drawings: Arc::default(),
            place: Follow::Stale,
        };
        let preview = self.features.previews.shown.entry(id).or_insert(new);
        // 本文が同じでも、画像のファイルは変わっているかもしれない
        preview.drawn = None;
        preview.place = at.map_or(Follow::Stale, Follow::Next);
        self.name_preview(id);
        self.show_buffer(id);
    }

    /// 元の名前と場所に合わせる。リンクは、元のファイルのある所から数える。
    fn name_preview(&mut self, id: BufferId) {
        let Some(preview) = self.features.previews.shown.get_mut(&id) else { return };
        let Some(source) = self.buffers.get(preview.source) else { return };
        let folder = source.dir().map(ToOwned::to_owned);
        let renamed = (preview.source_name != source.name).then(|| {
            preview.source_name.clone_from(&source.name);
            format!("*{}: {}*", label(preview.format), source.name)
        });
        let renamed = renamed.map(|name| self.buffers.unique_name(&name, Some(id)));
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        buffer.folder = folder;
        renamed.into_iter().for_each(|name| buffer.name = name);
    }

    pub(crate) fn preview_label(&self, id: BufferId) -> Option<&'static str> {
        self.features.previews.shown.get(&id).map(|p| label(p.format))
    }

    /// 見えているプレビューの元か配色が変わっていれば、読み直す。続けて打つ間は、前の返事が来てから次を頼む。
    pub(crate) fn keep_previews(&mut self) {
        let ids: Vec<_> = self.features.previews.shown.keys().copied().collect();
        for id in ids {
            self.name_preview(id);
            let Some((task, seq, looks)) = self.next_typeset(id) else { continue };
            let Some(preview) = self.features.previews.shown.get_mut(&id) else { continue };
            let source = preview.source;
            // 次を頼まないときも、前のものはもう要らない
            let old = preview.running.take();
            if task.is_none() {
                preview.drawn = Some((seq, looks.clone()));
            }
            old.into_iter().for_each(|old| self.cancel(old.request));
            let Some(task) = task else {
                self.echo("Too large to preview");
                continue;
            };
            let request = self.start_from(source, task, id, |e, answer, _| e.typeset(answer));
            if let Some(preview) = self.features.previews.shown.get_mut(&id) {
                preview.running = Some(Running { request, seq, looks, is_shown: false });
            }
        }
    }

    /// 頼み直すなら、何の版をどの見た目で。大きすぎるなら、頼むものは無い。
    fn next_typeset(&self, id: BufferId) -> Option<(Option<Task>, u64, Looks)> {
        let preview = self.features.previews.shown.get(&id).filter(|_| !self.windows_of(id).is_empty())?;
        let source = self.buffers.get(preview.source).filter(|b| !b.is_unread)?;
        let (seq, settings) = (source.log().seq(), self.settings());
        let is_now = |drawn: u64, looks: &Looks| drawn == seq && looks.is(settings, source.dir());
        let is_enough = match (&preview.running, &preview.drawn) {
            (Some(running), _) => !running.is_shown || is_now(running.seq, &running.looks),
            (None, Some((drawn, looks))) => is_now(*drawn, looks),
            (None, None) => false,
        };
        if is_enough {
            return None;
        }
        let looks = Looks::of(settings, source.dir());
        let task = (source.text().len() <= MAX_BYTES).then(|| Task::Typeset {
            text: source.text().clone(),
            format: preview.format,
            ink: ink(settings),
            dir: looks.dir.clone(),
            drawings: preview.drawings.clone(),
        });
        Some((task, seq, looks))
    }

    fn typeset(&mut self, answer: Answer) {
        let Some(id) = answer.owner else { return };
        let Some(preview) = self.features.previews.shown.get_mut(&id) else { return };
        let Some(mut running) = preview.running.take_if(|r| r.request == answer.request) else { return };
        let Reply::Typeset { sheet, drawings } = answer.reply else { return };
        preview.drawings = drawings;
        if answer.is_last {
            preview.drawn = Some((running.seq, running.looks));
        } else {
            running.is_shown = true;
            preview.running = Some(running);
        }
        if let Follow::Seen(_) = preview.place {
            preview.place = Follow::Stale;
        }
        // 並びが変わったので、番号で覚えたものは当てにならない
        self.features.previews.copied.take_if(|(buffer, ..)| *buffer == id);
        if let Some(buffer) = self.buffers.get_mut(id) {
            buffer.show_sheet(*sheet);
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
        Format::Html => "HTML Preview",
        Format::Text => "Text Preview",
    }
}
