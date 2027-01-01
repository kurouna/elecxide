//! 色分けと見出しを裏のスレッドで求める。どちらも同じ構文木を使う。
//!
//! 追い付かないときは、途中の版を飛ばして最新だけを求める。

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use constants::syntax::{KEEP_BYTES, MARGIN_BYTES, MAX_BYTES, OUTLINE_BYTES};
use editor::{BufferId, Editor, HostEvent, Symbol, TextMeasure};
use syntax::Document;
use text::{Change, Patch, Text};

use crate::backlog::Backlog;
use crate::session::Wake;
use crate::shelf::Shelf;
use crate::worker::tasks::answer_of;

struct Job {
    language: &'static str,
    seq: u64,
    text: Text,
    /// 前に頼んだ版からの変更。分からなければ `None`。
    changes: Option<Vec<Change>>,
    /// 色を求める範囲。
    ranges: Vec<Range<usize>>,
    /// 見出しも求める。
    outline: bool,
}

#[derive(Default)]
struct Queue {
    backlog: Backlog<BufferId, Job>,
    stopped: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// 頼んだ内容。同じことを 2 度頼まない。
struct Asked {
    language: &'static str,
    seq: u64,
    ranges: Vec<Range<usize>>,
    outline: bool,
}

pub(crate) struct Analyst {
    shared: Arc<Shared>,
    asked: BTreeMap<BufferId, Asked>,
    events: Sender<HostEvent>,
    wake: Wake,
}

impl Analyst {
    pub fn start(events: Sender<HostEvent>, wake: Wake) -> Self {
        let shared = Arc::<Shared>::default();
        let worker = shared.clone();
        let (to, notify) = (events.clone(), wake.clone());
        let named = thread::Builder::new().name("analyst".into());
        named.spawn(move || run(&worker, &to, &notify)).expect("a thread");
        Self { shared, asked: BTreeMap::new(), events, wake }
    }

    /// 見えている所の色と、要る見出しが古ければ頼む。どちらも要らなくなったバッファは忘れる。
    pub fn refresh(&mut self, editor: &Editor, measure: &dyn TextMeasure) {
        let has_colors = editor.settings().font_lock;
        // 編集器が持っている見出しは 1 つ分だけ。ほかのバッファに戻ったら、また求める
        if let Some(id) = editor.outlined() {
            self.asked.iter_mut().filter(|(other, _)| **other != id).for_each(|(_, a)| a.outline = false);
        }
        let mut visible: BTreeMap<BufferId, Vec<Range<usize>>> = BTreeMap::new();
        if has_colors {
            for (id, range) in editor.visible_ranges(measure) {
                visible.entry(id).or_default().push(range);
            }
        }
        if let Some(id) = editor.outlined() {
            visible.entry(id).or_default();
        }
        // 見えているものには、一覧に出ない、履歴の再生のための写しもある
        for (id, shown) in visible {
            let Some(buffer) = editor.buffer_of(id) else { continue };
            let (text, seq, language) = (buffer.text(), buffer.log().seq(), buffer.language.name);
            let has_tree = text.len() <= MAX_BYTES && syntax::has_colors(language);
            let shown = if has_tree { shown } else { Vec::new() };
            let outline = editor.outlined() == Some(id);
            if shown.is_empty() && !outline {
                continue;
            }
            let before = self.asked.get(&id).filter(|a| a.language == language);
            let same = before.filter(|a| a.seq == seq);
            let is_covered = |a: &Asked| {
                shown.iter().all(|s| a.ranges.iter().any(|r| r.start <= s.start && s.end <= r.end))
            };
            let has_outline = !outline || same.is_some_and(|a| a.outline);
            if has_outline && same.is_some_and(is_covered) {
                continue;
            }
            let is_new = !has_outline;
            let outline = outline || same.is_some_and(|a| a.outline);
            let changes = before
                .and_then(|a| Some(buffer.log().since(a.seq)?.flat_map(Patch::changes).copied().collect()));
            let widen = |r: &Range<usize>| {
                text.floor(r.start.saturating_sub(MARGIN_BYTES))
                    ..text.floor((r.end + MARGIN_BYTES).min(text.len()))
            };
            let ranges: Vec<_> = shown.iter().map(widen).collect();
            self.asked.insert(id, Asked { language, seq, ranges: ranges.clone(), outline });
            let is_readable =
                if syntax::reads_lines(language) { text.len() <= OUTLINE_BYTES } else { has_tree };
            let can_outline = is_readable && syntax::has_outline(language);
            if is_new && !can_outline {
                let _ = self.events.send(HostEvent::Outlined { buffer: id, seq, symbols: None });
                (self.wake)();
            }
            let outline = is_new && can_outline;
            if outline || !ranges.is_empty() {
                self.send(id, Job { language, seq, text: text.clone(), changes, ranges, outline });
            }
        }
        self.forget(|id| editor.buffer_of(id).is_none() || !has_colors && editor.outlined() != Some(id));
    }

    fn forget(&mut self, is_gone: impl Fn(BufferId) -> bool) {
        let gone: Vec<_> = self.asked.keys().copied().filter(|id| is_gone(*id)).collect();
        if !gone.is_empty() {
            self.asked.retain(|id, _| !gone.contains(id));
            let mut queue = self.shared.lock();
            gone.into_iter().for_each(|id| queue.backlog.forget(id));
            self.shared.ready.notify_one();
        }
    }

    fn send(&self, id: BufferId, mut job: Job) {
        self.shared.lock().backlog.put(id, |waiting| {
            // まだ手を付けていない仕事は、変更をつないで 1 つにする
            if let Some(waiting) = waiting.filter(|w| w.language == job.language) {
                job.outline |= waiting.outline && waiting.seq == job.seq;
                job.changes = waiting.changes.zip(job.changes.take()).map(|(mut a, b)| {
                    a.extend(b);
                    a
                });
            }
            job
        });
        self.shared.ready.notify_one();
    }
}

impl Drop for Analyst {
    fn drop(&mut self) {
        self.shared.lock().stopped = true;
        self.shared.ready.notify_one();
    }
}

fn run(shared: &Shared, events: &Sender<HostEvent>, wake: &Wake) {
    let mut documents = Shelf::new(KEEP_BYTES);
    loop {
        let (id, job) = {
            let mut queue = shared.lock();
            loop {
                if queue.stopped {
                    return;
                }
                for id in queue.backlog.take_gone() {
                    documents.take(&id);
                }
                if let Some(next) = queue.backlog.pop() {
                    break next;
                }
                queue = shared.ready.wait(queue).unwrap_or_else(PoisonError::into_inner);
            }
        };
        // 1 つ落ちても、ほかのバッファの色は求め続ける。見出しは、頼んだ側が待っているので、無いと答える
        let awaited = job.outline.then_some(HostEvent::Outlined { buffer: id, seq: job.seq, symbols: None });
        let fell = |_| {
            awaited.into_iter().for_each(|event| _ = events.send(event));
            wake();
        };
        answer_of(|| analyze(id, job, &mut documents, shared, events, wake), fell);
    }
}

type Documents = Shelf<BufferId, (&'static str, Document)>;

fn analyze(
    id: BufferId,
    job: Job,
    documents: &mut Documents,
    shared: &Shared,
    events: &Sender<HostEvent>,
    wake: &Wake,
) {
    // 範囲だけが違う次の仕事は、同じ木を使うので、途中でやめる理由にはならない
    let is_old = || {
        let queue = shared.lock();
        let is_newer = |next: &Job| (next.seq, next.language) != (job.seq, job.language);
        queue.stopped || queue.backlog.is_gone(&id) || queue.backlog.waiting(&id).is_some_and(is_newer)
    };
    let outlined = |found: Option<Vec<syntax::Symbol>>| {
        let symbols = found?.into_iter().map(symbol).collect();
        Some(HostEvent::Outlined { buffer: id, seq: job.seq, symbols: Some(symbols) })
    };
    let tell = |event: Option<HostEvent>| {
        // 相手がもういなければ、`stopped` が立って終わる
        event.into_iter().for_each(|event| _ = events.send(event));
        wake();
    };
    let of_lines = job.outline && syntax::reads_lines(job.language);
    let of_tree = job.outline && !of_lines;
    // 使わなくても手放す。変更を伝えない木は、本文とずれる
    let document = match documents.take(&id) {
        _ if job.ranges.is_empty() && !of_tree => None,
        Some((language, document)) if language == job.language => Some(document),
        _ => Document::new(job.language),
    };
    // 色は先に見せる
    if let Some(mut document) = document {
        if document.update(job.text.clone(), job.changes.as_deref(), &is_old) {
            if !job.ranges.is_empty() {
                let spans = job.ranges.into_iter().flat_map(|r| document.faces(r)).collect();
                tell(Some(HostEvent::Highlighted {
                    buffer: id,
                    seq: job.seq,
                    language: job.language,
                    spans,
                }));
            }
            if of_tree {
                tell(outlined(document.outline(&is_old)));
            }
        }
        documents.put(id, job.text.len(), (job.language, document));
    }
    if of_lines {
        tell(outlined(syntax::outline_of_lines(job.language, &job.text, &is_old)));
    }
}

fn symbol(s: syntax::Symbol) -> Symbol {
    Symbol { name: s.name, kind: s.kind, face: s.face, start: s.range.start, depth: s.depth }
}
