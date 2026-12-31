//! 子プロセスを動かし、出力・入力・終わり・中止を 1 本の列で待つ。待つ間は何もしない。

pub mod agent;
pub mod control;
pub mod decoder;
pub mod gather;
pub mod lines;
pub mod live;
mod pace;

use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Instant;

use constants::process::{PIPE_BYTES, PIPE_GRACE, PIPE_PATIENCE, READ_CHUNK};
use editor::{Order, is_network};
use platform::Tree;

use control::{Control, Notice, Permit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stream {
    Output,
    Errors,
}

/// 届いた分。`done` で返すまで、その流れの続きは読まない。だから、溜まり続けることが無い。
struct Chunk {
    stream: Stream,
    bytes: Vec<u8>,
    len: usize,
    back: Sender<Vec<u8>>,
}

impl Chunk {
    fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    fn done(self) {
        // 読む側が先に終わっていれば、返す相手がいない
        let _ = self.back.send(self.bytes);
    }
}

enum Signal {
    Chunk(Chunk),
    /// 流れの 1 つを読み終えた。
    Closed,
    /// 子が、もう入力を読まない。終わったからのことも、口だけを閉じたこともある。
    Deaf,
    /// 子が終わった。その番号。
    Exited(Option<i32>),
    Order(Order),
    Stop,
}

/// 子へ送る口。手放すと、子の入力が終わる。
struct Input {
    lines: Sender<Vec<u8>>,
    unread: Arc<AtomicUsize>,
}

impl Input {
    /// 読まれるのを待たない。終わった相手に送っても、読む相手がいないだけ。
    fn send(&self, bytes: Vec<u8>) {
        let len = bytes.len();
        // 先に数える。後だと、読まれた分を先に引いてしまう
        self.unread.fetch_add(len, Relaxed);
        if self.lines.send(bytes).is_err() {
            self.unread.fetch_sub(len, Relaxed);
        }
    }

    /// まだ読まれていないバイト数。
    fn unread(&self) -> usize {
        self.unread.load(Relaxed)
    }
}

struct Running<'a> {
    tree: Tree,
    signals: Receiver<Signal>,
    input: Input,
    _permit: Permit<'a>,
}

/// `dir` で動かす。
///
/// `cmd.exe` は、ネットワークの上に居られないと、黙って Windows のフォルダで動く。そこのファイルを変えさせない。
pub(crate) fn enter(command: &mut Command, dir: &Path) -> io::Result<()> {
    if is_network(dir) {
        return Err(io::Error::other("it is a network folder"));
    }
    command.current_dir(dir);
    Ok(())
}

impl<'a> Running<'a> {
    /// 出力とエラー出力を分けて読む。`takes_input` でなければ、読みに来たものはすぐ終わりに着く。もう止められていれば `None`。
    fn start(
        mut command: Command,
        takes_input: bool,
        is_tied: bool,
        control: &'a Control,
    ) -> io::Result<Option<Self>> {
        let Some(permit) = control.permit() else { return Ok(None) };
        command.stdin(if takes_input { Stdio::piped() } else { Stdio::null() });
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let (sender, signals) = channel();
        let (mut child, tree) = spawn(&mut command, is_tied)?;
        read_on(Stream::Output, child.stdout.take(), sender.clone());
        read_on(Stream::Errors, child.stderr.take(), sender.clone());
        Ok(Some(Self::watch(child, tree, sender, signals, (control, permit))))
    }

    /// 出力とエラー出力を、書かれた順のまま 1 つの流れ (`Stream::Output`) として読む。もう止められていれば `None`。
    fn start_merged(mut command: Command, control: &'a Control) -> io::Result<Option<Self>> {
        let Some(permit) = control.permit() else { return Ok(None) };
        let (reader, writer) = io::pipe()?;
        command.stdin(Stdio::piped()).stdout(writer.try_clone()?).stderr(writer);
        let (sender, signals) = channel();
        let (child, tree) = spawn(&mut command, true)?;
        // こちらの書き口を閉じる。残っていると、流れが終わらない
        drop(command);
        read_on(Stream::Output, Some(reader), sender.clone());
        Ok(Some(Self::watch(child, tree, sender, signals, (control, permit))))
    }

    fn watch(
        mut child: Child,
        tree: Tree,
        sender: Sender<Signal>,
        signals: Receiver<Signal>,
        (control, permit): (&Control, Permit<'a>),
    ) -> Self {
        let listener = sender.clone();
        control.listen(move |notice| {
            // もう終わった仕事なら、することが無い
            let _ = listener.send(match notice {
                Notice::Order(order) => Signal::Order(order),
                Notice::Stop => Signal::Stop,
            });
        });
        let (lines, sent) = channel::<Vec<u8>>();
        let unread = Arc::<AtomicUsize>::default();
        let input = Input { lines, unread: unread.clone() };
        if let Some(mut pipe) = child.stdin.take() {
            // 読まれるのをここで待つと、止められなくなる
            let refused = sender.clone();
            thread::spawn(move || {
                let written = sent.iter().try_for_each(|line| {
                    pipe.write_all(&line).and_then(|()| pipe.flush())?;
                    unread.fetch_sub(line.len(), Relaxed);
                    io::Result::Ok(())
                });
                if written.is_err() {
                    // 待つのをやめた後なら、受け取る人がいない
                    let _ = refused.send(Signal::Deaf);
                }
            });
        }
        thread::spawn(move || {
            let code = child.wait().ok().and_then(|status| status.code());
            let _ = sender.send(Signal::Exited(code));
        });
        Self { tree, signals, input, _permit: permit }
    }

    fn next(&self, due: Option<Instant>) -> Option<Signal> {
        next(&self.signals, due)
    }
}

/// 子が終わった後の、残りの出力の待ち方。
///
/// 裏に残るプログラムを子が起こしていると、出力はいつまでも閉じない。だから、静かになるか、子の書いた分を受け取り終えたら待つのを
/// やめる。終わってからの時間だけで切ると、受け取っている途中のものまで捨ててしまう。
struct Tail {
    due: Instant,
    limit: Instant,
    room: usize,
}

impl Tail {
    fn new() -> Self {
        let now = Instant::now();
        Self { due: now + PIPE_GRACE, limit: now + PIPE_PATIENCE, room: PIPE_BYTES }
    }

    /// `len` バイトを受け取り、読む側が続きを読めるようになった。ここから待ち直す。
    fn took(&mut self, len: usize) {
        self.room = self.room.saturating_sub(len);
        self.due = (Instant::now() + PIPE_GRACE).min(self.limit);
    }

    /// 残りは、子の書いたものではない。
    fn is_full(&self) -> bool {
        self.room == 0
    }
}

pub(crate) fn spawn(command: &mut Command, is_tied: bool) -> io::Result<(Child, Tree)> {
    platform::hide_console(command);
    if is_tied { Tree::spawn_tied(command) } else { Tree::spawn(command) }
}

/// 次の知らせ。`due` までに無ければ `None`。
fn next(signals: &Receiver<Signal>, due: Option<Instant>) -> Option<Signal> {
    match due {
        Some(due) => signals.recv_timeout(due.saturating_duration_since(Instant::now())).ok(),
        None => signals.recv().ok(),
    }
}

/// 届いている分だけを読む。もう来なければ `None`。
///
/// 読めなくなったときも、読めた所までを使う。何が起きたかは、子の終わり方で分かる。
pub fn read_some(pipe: &mut impl Read, bytes: &mut [u8]) -> Option<usize> {
    loop {
        match pipe.read(bytes) {
            // 合図に割り込まれただけで、流れは終わっていない
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            read => return read.ok().filter(|len| *len > 0),
        }
    }
}

/// 1 つの流れを裏で読み続ける。
fn read_on(stream: Stream, pipe: Option<impl Read + Send + 'static>, signals: Sender<Signal>) {
    thread::spawn(move || {
        let (back, returned) = channel();
        let (mut pipe, mut bytes) = (pipe, vec![0; READ_CHUNK]);
        while let Some(len) = pipe.as_mut().and_then(|pipe| read_some(pipe, &mut bytes)) {
            if signals.send(Signal::Chunk(Chunk { stream, bytes, len, back: back.clone() })).is_err() {
                return;
            }
            let Ok(again) = returned.recv() else { return };
            bytes = again;
        }
        // 待つのをやめた後なら、受け取る人がいない
        let _ = signals.send(Signal::Closed);
    });
}
