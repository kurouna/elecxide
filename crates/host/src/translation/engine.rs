//! llama-server を起こし、片を訳させる。
//!
//! 頼み、届いたバイト、プロセスの終わりを 1 本の列で待つので、何を待っていても、すぐやめられる。

use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use plamo::elecdex::{self, Attempt, Setup};
use plamo::http::{Request, Response};
use plamo::server::{self, Completion, End};
use plamo::{Origin, Prompt, Unshield};
use translate::{Answer, Engine, Event, Halt, Job, Order, Passage, Translation};

use super::disk::Disk;
use super::wire::{Call, Got};
use super::{Launcher, Patience, Process};
use crate::process::control::{Control, Permit};

pub(super) enum Signal {
    Order(Order),
    Stop,
    /// その番号の問いに届いたもの。
    Got(u64, Got),
    /// その番号で起こしたエンジンが終わった。
    Exited(u64, Option<i32>),
}

/// 待っている間に起きたこと。
enum Happened {
    Got(Got),
    Exited(Option<i32>),
    /// 時間が来た。
    Elapsed,
}

/// 問いに答えが返らなかった。
enum Trouble {
    Canceled,
    /// 待つ時間を過ぎた。
    Silent,
    /// つながらないか、途中で切れたか、HTTP として読めない。
    Broken,
    Exited(Option<i32>),
}

/// 訳すサーバー。
#[derive(Clone)]
struct Server {
    origin: Origin,
    /// 自分で起こしたものだけが持つ。画面にも記録にも出さない。
    key: Option<String>,
    context: u32,
    /// 訳している間、何も届かないのを待つ時間。
    stall: Duration,
}

/// 自分で起こしたサーバー。手放すと止まる。
struct Own<'a> {
    engine: elecdex::Engine,
    // 止めてから、札を返す
    process: Box<dyn Process>,
    _permit: Permit<'a>,
}

/// 翻訳を受ける机。1 度に 1 つを訳す。
pub(super) struct Desk<'a> {
    home: &'a Path,
    launcher: &'a dyn Launcher,
    patience: Patience,
    control: &'a Control,
    sender: Sender<Signal>,
    signals: Receiver<Signal>,
    is_stopped: bool,
    /// 次に訳すもの。新しい頼みは、前のものと入れ替わる。
    next: Option<(u64, Job)>,
    current: Option<u64>,
    /// 1 つでも引き受けた。
    has_worked: bool,
    server: Option<Server>,
    own: Option<Own<'a>>,
    /// これから起こすもの。
    wanted: Option<elecdex::Engine>,
    /// 最後の問いと、最後に起こしたエンジンの番号。前のものの知らせは捨てる。
    calls: u64,
    starts: u64,
}

fn exited(code: Option<i32>) -> String {
    code.map_or("exited".into(), |code| format!("exited (code {code})"))
}

impl<'a> Desk<'a> {
    pub fn new(
        home: &'a Path,
        launcher: &'a dyn Launcher,
        patience: Patience,
        control: &'a Control,
        (sender, signals): (Sender<Signal>, Receiver<Signal>),
    ) -> Self {
        Self {
            home,
            launcher,
            patience,
            control,
            sender,
            signals,
            is_stopped: false,
            next: None,
            current: None,
            has_worked: false,
            server: None,
            own: None,
            wanted: None,
            calls: 0,
            starts: 0,
        }
    }

    /// 次の頼み。`None` なら、もう用は無い。
    pub fn next_job(&mut self) -> Option<(u64, Job)> {
        self.current = None;
        let limit = if self.own.is_some() { self.patience.idle } else { self.patience.first };
        let due = Instant::now() + limit;
        while self.next.is_none() || self.is_stopped {
            // 残しておくエンジンが無ければ、待っている意味も無い
            if self.is_stopped || (self.has_worked && self.own.is_none()) {
                return None;
            }
            match self.wait(due) {
                Ok(Happened::Elapsed) => return None,
                Ok(Happened::Exited(_)) => self.let_go(),
                Ok(Happened::Got(_)) | Err(_) => {}
            }
        }
        let (id, job) = self.next.take()?;
        (self.current, self.has_worked) = (Some(id), true);
        Some((id, job))
    }

    pub fn translate(&mut self, job: &Job, tell: &mut dyn FnMut(Event)) -> Result<Translation, Halt> {
        let found = elecdex::find(self.home, &Disk).map_err(|why| {
            // もう選ばれていないものを、使わないまま残さない
            self.let_go();
            Halt::Failed(why)
        })?;
        match found {
            Setup::External(origin) => {
                self.let_go();
                self.server = Some(self.visit(origin)?);
            }
            Setup::Own(engine) if self.own.as_ref().is_some_and(|own| own.engine == engine) => {}
            Setup::Own(engine) => {
                self.let_go();
                self.wanted = Some(engine);
            }
        }
        translate::translate(job, self, tell)
    }

    /// 使っていたサーバーから離れる。自分で起こしたものは止まる。
    fn let_go(&mut self) {
        (self.server, self.own, self.wanted) = (None, None, None);
        // 止めたものが終わった知らせを、次に使うサーバーのものと取り違えない
        self.starts += 1;
    }

    /// 次に起きること。やめるように言われたら `Err`。
    fn wait(&mut self, due: Instant) -> Result<Happened, Trouble> {
        loop {
            let left = due.saturating_duration_since(Instant::now());
            let Ok(signal) = self.signals.recv_timeout(left) else { return Ok(Happened::Elapsed) };
            match signal {
                Signal::Stop => {
                    self.is_stopped = true;
                    return Err(Trouble::Canceled);
                }
                Signal::Order(Order::Translate(id, job)) => {
                    self.next = Some((id, job));
                    return Err(Trouble::Canceled);
                }
                Signal::Order(Order::Cancel(id)) => {
                    self.next.take_if(|(next, _)| *next == id);
                    if self.current == Some(id) {
                        return Err(Trouble::Canceled);
                    }
                }
                Signal::Got(call, got) if call == self.calls => return Ok(Happened::Got(got)),
                Signal::Exited(start, code) if start == self.starts => return Ok(Happened::Exited(code)),
                Signal::Got(..) | Signal::Exited(..) => {}
            }
        }
    }

    /// 尋ねて、答えの本文を届いた順に `hear` へ渡す。`hear` が `true` を返したら、残りは聞かない。
    ///
    /// `limit` は答え終わるまでの時間。`renews` なら、何かが届くたびに数え直す。
    fn ask(
        &mut self,
        server: &Server,
        request: &Request,
        (limit, renews): (Duration, bool),
        hear: &mut dyn FnMut(u16, &[u8]) -> bool,
    ) -> Result<u16, Trouble> {
        self.calls += 1;
        let (number, sender) = (self.calls, self.sender.clone());
        let bytes = request.to_bytes(&server.origin, server.key.as_deref());
        let _call =
            Call::new(server.origin.addresses.clone(), bytes, self.patience.call.min(limit), move |got| {
                // もう終わった仕事なら、することが無い
                let _ = sender.send(Signal::Got(number, got));
            });
        let (mut response, mut due) = (Response::default(), Instant::now() + limit);
        loop {
            match self.wait(due)? {
                Happened::Got(Got::Bytes(bytes)) => {
                    let body = response.take(&bytes).map_err(|_| Trouble::Broken)?;
                    if renews {
                        due = Instant::now() + limit;
                    }
                    let Some(status) = response.status() else { continue };
                    if hear(status, &body) || response.is_done() {
                        return Ok(status);
                    }
                }
                Happened::Got(Got::Closed) => {
                    response.close().map_err(|_| Trouble::Broken)?;
                    return response.status().ok_or(Trouble::Broken);
                }
                Happened::Got(Got::Refused) => return Err(Trouble::Broken),
                Happened::Exited(code) => return Err(Trouble::Exited(code)),
                Happened::Elapsed => return Err(Trouble::Silent),
            }
        }
    }

    // --- サーバー ---

    /// 使う人が動かしているサーバーが、使えるものか。
    fn visit(&mut self, origin: Origin) -> Result<Server, Halt> {
        let at = format!("elecdex TRANSLATE server at http://{}", origin.host);
        let stall = self.patience.stall;
        let mut server = Server { origin, key: None, context: 0, stall };
        let mut body = Vec::new();
        let hear = &mut |_, bytes: &[u8]| {
            body.extend(bytes);
            false
        };
        let failed = |why: &str| Halt::Failed(format!("{at} {why}"));
        match self.ask(&server, &server::props(), (self.patience.call, false), hear) {
            Ok(200) => {}
            Ok(401) => return Err(failed("needs an API key: not supported")),
            Ok(status) => return Err(failed(&format!("returned HTTP {status}"))),
            Err(Trouble::Canceled) => return Err(Halt::Canceled),
            Err(_) => return Err(failed("is not responding: start it or change it in elecdex")),
        }
        server.context =
            server::context_of(&body).ok_or_else(|| failed("is not running PLaMo 3 Translate"))?;
        Ok(server)
    }

    /// 起こして、使えるようになるまで待つ。起きなければ、その理由。
    fn start(&mut self, engine: &elecdex::Engine, attempt: &Attempt) -> Result<Result<(), String>, Halt> {
        // 止める人が知らないうちに起こさない
        let permit = self.control.permit().ok_or(Halt::Canceled)?;
        let (port, key) = match free_port().and_then(|port| Ok((port, new_key()?))) {
            Ok(made) => made,
            Err(e) => return Ok(Err(e.to_string())),
        };
        self.starts += 1;
        let (number, sender) = (self.starts, self.sender.clone());
        let ended = move |code| {
            // もう終わった仕事なら、することが無い
            let _ = sender.send(Signal::Exited(number, code));
        };
        let process = match self.launcher.launch(&engine.launch(attempt, port, &key), Box::new(ended)) {
            Ok(process) => process,
            Err(e) => return Ok(Err(e.to_string())),
        };
        // ここから先で戻ると、起こしたものは止まる
        let own = Own { engine: engine.clone(), process, _permit: permit };
        let extra = self.patience.per_gigabyte * u32::try_from(engine.bytes.div_ceil(1 << 30)).unwrap_or(1);
        let (origin, stall) = (Origin::own(port), self.patience.stall.max(extra));
        // 起きたかを尋ねるのに、合い言葉は要らない。ポートを先に取った別のものが、答えているかもしれない
        let mut server = Server { origin, key: None, context: engine.context, stall };
        let due = Instant::now() + self.patience.start + extra;
        loop {
            let left = due.saturating_duration_since(Instant::now()).min(self.patience.call);
            match self.ask(&server, &server::health(), (left, false), &mut |_, _| false) {
                Ok(200) if !own.process.hears(port) => {
                    return Ok(Err("another program took its port".into()));
                }
                Ok(200) => {
                    server.key = Some(key);
                    (self.server, self.own) = (Some(server), Some(own));
                    return Ok(Ok(()));
                }
                Err(Trouble::Exited(code)) => return Ok(Err(exited(code))),
                Err(Trouble::Canceled) => return Err(Halt::Canceled),
                Ok(_) | Err(Trouble::Silent | Trouble::Broken) => {}
            }
            let pause = Instant::now() + self.patience.poll;
            loop {
                match self.wait(pause) {
                    Ok(Happened::Elapsed) => break,
                    Ok(Happened::Exited(code)) => return Ok(Err(exited(code))),
                    Ok(Happened::Got(_)) => {}
                    Err(_) => return Err(Halt::Canceled),
                }
            }
            if Instant::now() >= due {
                return Ok(Err("timed out while loading the model".into()));
            }
        }
    }

    // --- 1 つの片 ---

    /// 訳している間の問い。答えなくなった自分のサーバーは、止めておき、次の翻訳で起こし直す。
    fn ask_to_work(&mut self, request: &Request, hear: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), Halt> {
        let server = self.server.clone().ok_or(Halt::Canceled)?;
        let (mut status, mut refusal) = (200, Vec::new());
        let result = self.ask(&server, request, (server.stall, true), &mut |code, bytes| {
            status = code;
            if code == 200 {
                return hear(bytes);
            }
            refusal.extend(bytes);
            false
        });
        let why = match result {
            Ok(200) => return Ok(()),
            Ok(status) => {
                let failure = server::failure(status, &refusal);
                return Err(Halt::Failed(format!("elecdex TRANSLATE server returned {failure}")));
            }
            Err(Trouble::Canceled) => return Err(Halt::Canceled),
            Err(Trouble::Silent) => "engine stopped responding".into(),
            Err(Trouble::Broken) => "server closed the connection before the translation finished".into(),
            Err(Trouble::Exited(code)) => format!("engine {}", exited(code)),
        };
        self.let_go();
        Err(Halt::Failed(format!("elecdex TRANSLATE {why}")))
    }

    fn count(&mut self, text: &str) -> Result<usize, Halt> {
        let mut body = Vec::new();
        self.ask_to_work(&server::tokenize(text), &mut |bytes| {
            body.extend(bytes);
            false
        })?;
        let count = server::count(&body);
        count.ok_or_else(|| Halt::Failed("elecdex TRANSLATE server returned an unexpected answer".into()))
    }
}

impl Engine for Desk<'_> {
    fn is_ready(&mut self) -> bool {
        self.server.is_some()
    }

    /// 起きなければ、次の起こし方を試す。GPU で動くものは、PC によっては起動で落ちる。
    fn prepare(&mut self) -> Result<(), Halt> {
        let engine = self.wanted.take().ok_or(Halt::Canceled)?;
        let mut reason = String::new();
        for attempt in &engine.attempts {
            match self.start(&engine, attempt)? {
                Ok(()) => return Ok(()),
                Err(why) => reason = why,
            }
        }
        Err(Halt::Failed(format!("elecdex TRANSLATE engine failed to start: {reason}")))
    }

    fn translate(&mut self, passage: &Passage<'_>, hear: &mut dyn FnMut(&str)) -> Result<Answer, Halt> {
        let context = self.server.as_ref().ok_or(Halt::Canceled)?.context;
        let source = self.count(passage.text)?;
        let mut fits = None;
        // 前の片を添えると収まらなければ、添えない
        for with_history in [true, false].into_iter().filter(|with| !with || !passage.history.is_empty()) {
            let prompt = Prompt::new(passage, with_history);
            let size = self.count(&prompt.0)?;
            if let Some(room) = server::room(context, source, size) {
                fits = Some(server::complete(&prompt, room));
                break;
            }
        }
        let Some(request) = fits else {
            let why = "A block is too long for the translation model: split it with blank lines";
            return Err(Halt::Failed(why.into()));
        };
        let (mut completion, mut end) = (Completion::default(), None);
        // 流すものと、終わりに渡すものは、同じ文字
        let (mut reader, mut text) = (Unshield::default(), String::new());
        let mut add = |part: &str| {
            if !part.is_empty() {
                hear(part);
                text += part;
            }
        };
        self.ask_to_work(&request, &mut |bytes| {
            for part in completion.take(bytes) {
                // 終わりの後に何か続いても、訳文ではない
                if end.is_none() {
                    add(&reader.take(&part.text));
                    end = part.end;
                }
            }
            end.is_some()
        })?;
        if let Some(part) = completion.finish().filter(|_| end.is_none()) {
            add(&reader.take(&part.text));
            end = part.end;
        }
        add(&reader.finish());
        // 終わりの印が無ければ、途中までしか届いていない。それを訳文にしない
        match end {
            Some(End::Failed(why)) => Err(Halt::Failed(format!("elecdex TRANSLATE server returned {why}"))),
            Some(end) => Ok(Answer { text, is_cut: matches!(end, End::Cut) }),
            None => {
                let why = "elecdex TRANSLATE server closed the connection before the translation finished";
                Err(Halt::Failed(why.into()))
            }
        }
    }
}

/// 空いているポート。使うまでに取られることがあるので、起きた後に、聞いているのが誰かを確かめる。
fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port())
}

/// この PC のほかのプロセスに、勝手に使わせないための合い言葉。起こすたびに替える。
fn new_key() -> io::Result<String> {
    Ok(platform::secret::<24>()?.iter().map(|byte| format!("{byte:02x}")).collect())
}
