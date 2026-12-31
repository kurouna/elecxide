//! クリップボードとのやり取り。
//!
//! 書くときも読むときも、前に写したアプリの応答を待たされることがある。書くのは裏に任せて待たず、読むのは上限まで待つ。

use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use constants::clipboard::{ATTEMPTS, FINISH_LIMIT, READ_LIMIT, RETRY_PAUSE};

/// OS のクリップボード。`version` のほかは待たされることがあるので、裏からだけ呼ぶ。
pub trait Board: Send + Sync + 'static {
    /// 中身が変わるたびに変わる番号。
    fn version(&self) -> Option<u32>;
    fn read(&self) -> io::Result<Option<String>>;
    /// 入れた後の番号を返す。すぐに別のアプリが写していれば `None`。
    fn write(&self, text: &str) -> io::Result<Option<u32>>;
}

struct Os;

impl Board for Os {
    fn version(&self) -> Option<u32> {
        platform::clipboard_version()
    }

    fn read(&self) -> io::Result<Option<String>> {
        platform::read_clipboard()
    }

    fn write(&self, text: &str) -> io::Result<Option<u32>> {
        platform::write_clipboard(text)
    }
}

enum Job {
    /// 文字と、頼まれたときの番号。
    Write(String, Option<u32>),
    Read(Sender<Option<String>>),
}

#[derive(Default)]
struct State {
    /// 頼まれて、まだ書いていない数。
    waiting: usize,
    /// 今もこの番号なら、中身は自分が最後に頼んだものより古いか、それ自身。
    ours: Option<u32>,
}

pub struct Clipboard {
    board: Arc<dyn Board>,
    state: Arc<Mutex<State>>,
    jobs: Option<Sender<Job>>,
    finished: Receiver<()>,
}

impl Clipboard {
    /// OS のものを使う。裏から使える口が無い OS では `None`。
    pub fn of_os() -> Option<Self> {
        platform::clipboard_version().map(|_| Self::new(Arc::new(Os)))
    }

    pub fn new(board: Arc<dyn Board>) -> Self {
        let (jobs, todo) = channel();
        let (finish, finished) = channel();
        let state = Arc::<Mutex<State>>::default();
        let worker = Worker { board: board.clone(), state: state.clone() };
        thread::spawn(move || {
            // 手放されるまで、`finished` の相手を生かしておく
            let _finish: Sender<()> = finish;
            worker.run(&todo);
        });
        Self { board, state, jobs: Some(jobs), finished }
    }

    /// 書くのを頼む。終わるのを待たない。
    pub fn write(&self, text: String) {
        lock(&self.state).waiting += 1;
        self.send(Job::Write(text, self.board.version()));
    }

    /// ほかのアプリが写した文字。中身が自分の書いたものか、文字でなければ `None`。
    pub fn read_others(&self) -> Option<String> {
        {
            let state = lock(&self.state);
            if state.waiting > 0 || state.ours.is_some() && state.ours == self.board.version() {
                return None;
            }
        }
        let (reply, answer) = channel();
        self.send(Job::Read(reply));
        answer.recv_timeout(READ_LIMIT).ok().flatten()
    }

    fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Drop for Clipboard {
    /// 頼まれた分は、終わる前に書く。応答しないアプリがあっても、上限までしか待たない。
    fn drop(&mut self) {
        self.jobs = None;
        let _ = self.finished.recv_timeout(FINISH_LIMIT);
    }
}

struct Worker {
    board: Arc<dyn Board>,
    state: Arc<Mutex<State>>,
}

impl Worker {
    fn run(&self, todo: &Receiver<Job>) {
        let mut next = None;
        while let Some(job) = next.take().or_else(|| todo.recv().ok()) {
            match job {
                Job::Write(mut text, mut asked) => {
                    let mut count = 1;
                    // 待っている間に新しいものが来ていれば、それだけを書く
                    while let Ok(job) = todo.try_recv() {
                        let Job::Write(newer, later) = job else {
                            next = Some(job);
                            break;
                        };
                        (text, asked) = (newer, later);
                        count += 1;
                    }
                    let version = retry(|| self.board.write(&text));
                    let mut state = lock(&self.state);
                    state.waiting -= count;
                    // 書けなくても、頼まれたときにあったものより自分のほうが新しい。その後に写されたものは、もっと新しい。
                    // ただし、頼まれた後に書いた、前の自分のものは除く。番号は増えていく
                    state.ours = version.unwrap_or_else(|_| state.ours.max(asked));
                }
                Job::Read(reply) => {
                    let _ = reply.send(retry(|| self.board.read()).ok().flatten());
                }
            }
        }
    }
}

/// ほかのアプリが開いている間は失敗するので、少し置いてやり直す。
fn retry<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut result = action();
    for _ in 1..ATTEMPTS {
        if result.is_ok() {
            break;
        }
        thread::sleep(RETRY_PAUSE);
        result = action();
    }
    result
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}
