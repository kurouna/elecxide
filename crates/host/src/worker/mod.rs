//! ファイルの読み書き。
//!
//! 書く仕事は 1 本の列で順に行うので、続けての保存が入れ替わらない。読む仕事も列に並び、自分より前の書き込みが
//! 済んだら別のスレッドで走る。だから保存した内容が必ず読め、しかも遅い読み込みが後の保存を待たせない。
//! PDF は作るのに何秒も掛かるので、書くものでも列に並べない。行き先はバッファのファイルではなく、書く前に確かめ直す。

pub mod paper;
pub mod preview;
pub mod running;
pub mod tasks;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;

use constants::files::{EXIT_TIMEOUT, TURN_TIMEOUT};
use editor::{HostEvent, OpenError, Request, SaveError, SaveRequest, Store, Task};
use serde_json::Value;

use crate::disk::{files, store};
use crate::process::control::Control;
use crate::session::Wake;

pub(crate) enum Job {
    Open(Request, PathBuf),
    Save(Request, SaveRequest),
    Rename {
        request: Request,
        from: PathBuf,
        to: PathBuf,
    },
    /// `after` の仕事が終わってから始める。
    Start {
        request: Request,
        task: Task,
        control: Arc<Control>,
        after: Vec<Arc<Control>>,
    },
    Remember {
        path: PathBuf,
        store: Store,
        key: &'static str,
        value: Value,
    },
    Include {
        path: PathBuf,
        key: &'static str,
        item: Value,
    },
}

pub(crate) struct Worker {
    jobs: Option<Sender<Job>>,
    /// スレッドが終わると閉じる。
    finished: Receiver<()>,
}

impl Worker {
    pub fn send(&self, job: Job) {
        // 相手のスレッドは `Worker` より先に終わらない
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// 頼んだ仕事が終わるのを待つ。応えないディスクでは待ち切らずに諦め、`false` を返す。
    #[must_use]
    pub fn finish(&mut self) -> bool {
        self.jobs = None;
        self.finished.recv_timeout(EXIT_TIMEOUT) == Err(RecvTimeoutError::Disconnected)
    }
}

/// `program` は、子に `Ctrl+C` を送るのと、図を描くのに使う自分の写し。
pub(crate) fn start(events: Sender<HostEvent>, wake: Wake, program: Option<PathBuf>) -> Worker {
    let (jobs, inbox): (_, Receiver<Job>) = channel();
    let (running, finished) = channel();
    thread::spawn(move || {
        let _running: Sender<()> = running;
        for job in inbox {
            let event = match job {
                Job::Open(request, path) => {
                    let (events, wake) = (events.clone(), wake.clone());
                    thread::spawn(move || {
                        let loaded = tasks::answer_of(|| files::load(&path), |e| Err(OpenError::Other(e)));
                        // 相手がもういなければ、読む人のいない結果になるだけ
                        let _ = events.send(HostEvent::Opened(request, loaded));
                        wake();
                    });
                    continue;
                }
                // 1 つ落ちても、この列は続ける。止まると、後の保存がすべて黙って消える
                Job::Save(request, save) => {
                    let saved = tasks::answer_of(|| files::save(&save), |e| Err(SaveError::Other(e)));
                    HostEvent::Saved(request, saved)
                }
                Job::Rename { request, from, to } => {
                    HostEvent::Renamed(request, tasks::answer_of(|| files::rename(&from, &to), Err))
                }
                Job::Start { request, task, control, after } => {
                    let (events, wake, program) = (events.clone(), wake.clone(), program.clone());
                    thread::spawn(move || {
                        let send = |reply, done| {
                            // 相手がもういなければ、読む人のいない結果になるだけ
                            let _ = events.send(HostEvent::Reply { request, reply, done });
                            wake();
                        };
                        tasks::to_the_end(&task, send, |send| {
                            if let Err(why) = tasks::have_ended(&after, TURN_TIMEOUT) {
                                return send(task.broken(why), true);
                            }
                            tasks::run(&task, program.as_deref(), &control, send);
                        });
                    });
                    continue;
                }
                Job::Include { path, key, item } => {
                    match tasks::answer_of(|| store::include(&path, key, item), Some) {
                        None => continue,
                        Some(notice) => HostEvent::Message(notice),
                    }
                }
                Job::Remember { path, store, key, value } => {
                    match tasks::answer_of(|| store::remember(&path, store, key, value), Some) {
                        None => continue,
                        Some(notice) => HostEvent::Message(notice),
                    }
                }
            };
            if events.send(event).is_err() {
                return;
            }
            wake();
        }
    });
    Worker { jobs: Some(jobs), finished }
}
