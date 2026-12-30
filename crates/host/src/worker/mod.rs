//! ファイルの読み書き。
//!
//! 書く仕事は 1 本の列で順に行うので、続けての保存が入れ替わらない。読む仕事も列に並び、自分より前の書き込みが
//! 済んだら別のスレッドで走る。だから保存した内容が必ず読め、しかも遅い読み込みが後の保存を待たせない。

pub mod preview;
pub mod tasks;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use constants::files::EXIT_TIMEOUT;
use editor::{HostEvent, Request, SaveRequest, Task};
use serde_json::Value;

use crate::files;
use crate::process::control::Control;
use crate::session::Wake;
use crate::store;

pub(crate) enum Job {
    Open(Request, PathBuf),
    Save(Request, SaveRequest),
    Rename { request: Request, from: PathBuf, to: PathBuf },
    Start { request: Request, task: Task, control: Arc<Control> },
    Remember { path: PathBuf, key: &'static str, value: Value },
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

    /// 頼んだ仕事が終わるのを待つ。応えないディスクでは待ち切らずに諦める。
    pub fn finish(&mut self) {
        self.jobs = None;
        let _ = self.finished.recv_timeout(EXIT_TIMEOUT);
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
                    let load = move || HostEvent::Opened(request, files::load(&path));
                    read(events.clone(), wake.clone(), load);
                    continue;
                }
                Job::Save(request, save) => HostEvent::Saved(request, files::save(&save)),
                Job::Rename { request, from, to } => HostEvent::Renamed(request, files::rename(&from, &to)),
                Job::Start { request, task, control } => {
                    let (events, wake, program) = (events.clone(), wake.clone(), program.clone());
                    thread::spawn(move || {
                        let send = |reply, done| {
                            // 相手がもういなければ、読む人のいない結果になるだけ
                            let _ = events.send(HostEvent::Reply { request, reply, done });
                            wake();
                        };
                        tasks::to_the_end(send, |send| tasks::run(&task, program.as_deref(), &control, send));
                    });
                    continue;
                }
                Job::Remember { path, key, value } => match store::remember(&path, key, value) {
                    Ok(()) => continue,
                    Err(reason) => HostEvent::Message(reason),
                },
            };
            if events.send(event).is_err() {
                return;
            }
            wake();
        }
    });
    Worker { jobs: Some(jobs), finished }
}

fn read(events: Sender<HostEvent>, wake: Wake, work: impl FnOnce() -> HostEvent + Send + 'static) {
    thread::spawn(move || {
        // 相手がもういなければ、読む人のいない結果になるだけ
        let _ = events.send(work());
        wake();
    });
}
