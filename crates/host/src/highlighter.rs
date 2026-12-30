//! 色分けを裏のスレッドで行う。追い付かないときは、途中の版を飛ばして最新だけを求める。

use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use constants::syntax::{KEEP_BYTES, MARGIN_BYTES, MAX_BYTES};
use editor::{BufferId, Editor, HostEvent, TextMeasure};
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
    ranges: Vec<Range<usize>>,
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
}

pub(crate) struct Highlighter {
    shared: Arc<Shared>,
    asked: BTreeMap<BufferId, Asked>,
}

impl Highlighter {
    pub fn start(events: Sender<HostEvent>, wake: Wake) -> Self {
        let shared = Arc::<Shared>::default();
        let worker = shared.clone();
        thread::spawn(move || run(&worker, &events, &wake));
        Self { shared, asked: BTreeMap::new() }
    }

    /// 見えている所の色が古ければ頼む。色分けを切っていれば、前のものも捨てる。
    pub fn refresh(&mut self, editor: &Editor, measure: &dyn TextMeasure) {
        if !editor.settings().font_lock {
            return self.forget(|_| true);
        }
        let mut visible: BTreeMap<BufferId, Vec<Range<usize>>> = BTreeMap::new();
        for (id, range) in editor.visible_ranges(measure) {
            visible.entry(id).or_default().push(range);
        }
        for (id, buffer) in editor.buffers() {
            let Some(shown) = visible.get(&id) else { continue };
            let (text, seq, language) = (buffer.text(), buffer.log().seq(), buffer.language.name);
            if text.len() > MAX_BYTES || !syntax::LANGUAGES.contains(&language) {
                continue;
            }
            let before = self.asked.get(&id).filter(|a| a.language == language);
            let is_covered = |a: &Asked| {
                shown.iter().all(|s| a.ranges.iter().any(|r| r.start <= s.start && s.end <= r.end))
            };
            if before.is_some_and(|a| a.seq == seq && is_covered(a)) {
                continue;
            }
            let changes = before
                .and_then(|a| Some(buffer.log().since(a.seq)?.flat_map(Patch::changes).copied().collect()));
            let widen = |r: &Range<usize>| {
                text.floor(r.start.saturating_sub(MARGIN_BYTES))
                    ..text.floor((r.end + MARGIN_BYTES).min(text.len()))
            };
            let ranges: Vec<_> = shown.iter().map(widen).collect();
            self.asked.insert(id, Asked { language, seq, ranges: ranges.clone() });
            self.send(id, Job { language, seq, text: text.clone(), changes, ranges });
        }
        self.forget(|id| editor.buffer_of(id).is_none());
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

impl Drop for Highlighter {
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
        let document = match documents.take(&id) {
            Some((language, document)) if language == job.language => Some(document),
            _ => Document::new(job.language),
        };
        let Some(mut document) = document else { continue };
        let is_stale = || {
            let queue = shared.lock();
            queue.stopped || queue.closed.contains(&id) || queue.jobs.contains_key(&id)
        };
        let size = job.text.len();
        if document.update(job.text, job.changes.as_deref(), &is_stale) {
            let spans = job.ranges.into_iter().flat_map(|r| document.faces(r)).collect();
            if events
                .send(HostEvent::Highlighted { buffer: id, seq: job.seq, language: job.language, spans })
                .is_err()
            {
                return;
            }
            wake();
        }
        documents.put(id, size, (job.language, document));
    }
}
