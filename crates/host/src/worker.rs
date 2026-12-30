//! ファイルの読み書き。
//!
//! 書く仕事は 1 本の列で順に行うので、続けての保存が入れ替わらない。読む仕事も列に並び、自分より前の書き込みが
//! 済んだら別のスレッドで走る。だから保存した内容が必ず読め、しかも遅い読み込みが後の保存を待たせない。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use compare::Comparison;
use constants::files::EXIT_TIMEOUT;
use editor::{FileList, HostEvent, Reply, Request, SaveRequest, Task};
use serde_json::Value;

use crate::files;
use crate::folders;
use crate::process::{control::Control, gather, live};
use crate::repository;
use crate::repository::git_process;
use crate::search;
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

/// `program` は、子に `Ctrl+C` を送るのに使う自分の写し。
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
                        run_task(request, &task, program.as_deref(), &control, &events, &wake)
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

fn run_task(
    request: Request,
    task: &Task,
    program: Option<&Path>,
    control: &Control,
    events: &Sender<HostEvent>,
    wake: &Wake,
) {
    // 始める前にやめたものは、何も変えない。返事を待つ人も、もういない
    if control.is_stopped() {
        return;
    }
    // 相手がもういなければ、読む人のいない結果になるだけ
    let send = |reply, done| {
        let _ = events.send(HostEvent::Reply { request, reply, done });
        wake();
    };
    match task {
        Task::ListDir { dir } => send(Reply::Entries(files::list(dir)), true),
        Task::Project { dir } => send(Reply::Project(repository::project(dir)), true),
        Task::Create { path, is_dir } => send(Reply::Done(files::create(path, *is_dir)), true),
        Task::Trash(path) => {
            let trashed = platform::trash(path).map(|()| path.clone());
            send(Reply::Done(trashed.map_err(|e| format!("Cannot trash {}: {e}", path.display()))), true);
        }
        Task::Git { root, is_trusted, operation } => {
            send(Reply::Git(git_process::run(root, *is_trusted, operation, control)), true);
        }
        Task::Stat(paths) => send(Reply::States(paths.iter().map(|p| files::state(p)).collect()), true),
        Task::Load { path } => send(Reply::Loaded(files::load(path)), true),
        Task::Compare { old, new, options } => {
            let found = Comparison::new(old, new, *options, &|| control.is_stopped());
            send(Reply::Compared(found), true);
        }
        Task::CompareFolders { old, new } => send(Reply::Folders(folders::compare(old, new, control)), true),
        Task::ListFiles { dir } => {
            let root = repository::root(dir);
            let list = |files, is_cut| Reply::Files(FileList { root: root.clone(), files, is_cut });
            let is_cut = search::list_files(&root, control, |files| send(list(files, false), false));
            send(list(Vec::new(), is_cut), true);
        }
        Task::Run(run) => send(Reply::Ran(gather::run(run, control)), true),
        Task::Shell { dir } => live::run(dir, program, control, send),
        Task::Grep(query) => {
            let summary = search::grep(query, control, |files| send(Reply::Matches(files), false));
            send(Reply::Searched(summary), true);
        }
    }
}
