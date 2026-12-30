//! 色分けと見出しを裏のスレッドで求める。どちらも同じ構文木を使う。
//!
//! 追い付かないときは、途中の版を飛ばして最新だけを求める。

use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use constants::syntax::{KEEP_BYTES, MARGIN_BYTES, MAX_BYTES, OUTLINE_BYTES};
use editor::{BufferId, Editor, HostEvent, Symbol, TextMeasure};
use syntax::Document;
use text::{Change, Patch, Text};

use crate::session::Wake;
use crate::shelf::Shelf;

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
    jobs: BTreeMap<BufferId, Job>,
    order: VecDeque<BufferId>,
    closed: Vec<BufferId>,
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
        thread::spawn(move || run(&worker, &to, &notify));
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
        for (id, buffer) in editor.buffers() {
            let (text, seq, language) = (buffer.text(), buffer.log().seq(), buffer.language.name);
            let has_tree = text.len() <= MAX_BYTES && syntax::LANGUAGES.contains(&language);
            let shown = visible.remove(&id).filter(|_| has_tree).unwrap_or_default();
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
            let can_outline = has_tree || (syntax::reads_lines(language) && text.len() <= OUTLINE_BYTES);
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
            self.shared.lock().closed.extend(gone);
            self.shared.ready.notify_one();
        }
    }

    fn send(&self, id: BufferId, mut job: Job) {
        let mut queue = self.shared.lock();
        match queue.jobs.remove(&id) {
            // まだ手を付けていない仕事は、変更をつないで 1 つにする
            Some(waiting) if waiting.language == job.language => {
                job.outline |= waiting.outline && waiting.seq == job.seq;
                job.changes = waiting.changes.zip(job.changes).map(|(mut a, b)| {
                    a.extend(b);
                    a
                });
            }
            Some(_) => {}
            None => queue.order.push_back(id),
        }
        queue.jobs.insert(id, job);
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
    let mut documents: Shelf<BufferId, (&'static str, Document)> = Shelf::new(KEEP_BYTES);
    loop {
        let (id, job) = {
            let mut queue = shared.lock();
            loop {
                if queue.stopped {
                    return;
                }
                for id in std::mem::take(&mut queue.closed) {
                    documents.take(&id);
                    queue.jobs.remove(&id);
                    queue.order.retain(|o| *o != id);
                }
                if let Some(id) = queue.order.pop_front()
                    && let Some(job) = queue.jobs.remove(&id)
                {
                    break (id, job);
                }
                queue = shared.ready.wait(queue).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let is_closed = |queue: &Queue| queue.stopped || queue.closed.contains(&id);
        // 範囲だけが違う次の仕事は、同じ木を使うので、途中でやめる理由にはならない
        let is_old = || {
            let queue = shared.lock();
            is_closed(&queue)
                || queue
                    .jobs
                    .get(&id)
                    .is_some_and(|next| (next.seq, next.language) != (job.seq, job.language))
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
        if syntax::reads_lines(job.language) {
            tell(outlined(syntax::outline_of_lines(job.language, &job.text, &is_old)));
            continue;
        }
        let document = match documents.take(&id) {
            Some((language, document)) if language == job.language => Some(document),
            _ => Document::new(job.language),
        };
        let Some(mut document) = document else { continue };
        let size = job.text.len();
        if document.update(job.text, job.changes.as_deref(), &is_old) {
            if !job.ranges.is_empty() {
                let spans = job.ranges.into_iter().flat_map(|r| document.faces(r)).collect();
                tell(Some(HostEvent::Highlighted {
                    buffer: id,
                    seq: job.seq,
                    language: job.language,
                    spans,
                }));
            }
            // 色は先に見せる
            if job.outline {
                tell(outlined(document.outline(&is_old)));
            }
        }
        documents.put(id, size, (job.language, document));
    }
}

fn symbol(s: syntax::Symbol) -> Symbol {
    Symbol { name: s.name, kind: s.kind, face: s.face, start: s.range.start, depth: s.depth }
}
