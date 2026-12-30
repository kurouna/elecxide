//! ファイルの読み書きをする 1 本のスレッド。頼まれた順に行うので、続けての保存が入れ替わらない。

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use editor::{HostEvent, Request, SaveRequest};
use serde_json::Value;

use crate::files;
use crate::session::Wake;
use crate::settings;

pub(crate) enum Job {
    Open(Request, PathBuf),
    Save(Request, SaveRequest),
    Rename { request: Request, from: PathBuf, to: PathBuf },
    List(Request, PathBuf),
    Remember { path: PathBuf, key: &'static str, value: Value },
}

/// `Worker` を捨てると、残りの仕事を終えてからスレッドも終わる。
pub(crate) fn start(events: Sender<HostEvent>, wake: Wake) -> Sender<Job> {
    let (jobs, inbox): (_, Receiver<Job>) = channel();
    thread::spawn(move || {
        for job in inbox {
            let event = match job {
                Job::Open(request, path) => HostEvent::Opened(request, files::load(&path)),
                Job::Save(request, save) => HostEvent::Saved(request, files::save(&save)),
                Job::Rename { request, from, to } => HostEvent::Renamed(request, files::rename(&from, &to)),
                Job::List(request, dir) => HostEvent::Listed(request, files::list(&dir)),
                Job::Remember { path, key, value } => match settings::remember(&path, key, value) {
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
    jobs
}
