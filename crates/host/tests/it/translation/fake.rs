//! 偽の elecdex のフォルダと、偽の llama-server。サーバーは、試験の中の本物のソケットで話す。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{fs, io, thread};

use editor::{Order as Tell, Reply};
use host::process::control::Control;
use host::translation::{Ended, Launcher, Patience, Process, serve};
use plamo::Launch;
use tempfile::TempDir;
use translate::{Event, Job, Language, Order, Report, Translation};

use crate::LIMIT;

pub const MODEL: &str = "plamo3-2b-q4km";

/// 起こされたときのふるまい。
#[derive(Clone, Copy, PartialEq)]
pub enum Start {
    Works,
    /// ポートを、ほかのプロセスに先に取られた。答えるのは、そのプロセス。
    Robbed,
    /// 起こせない。
    Missing,
    /// 読み込みの途中で終わる。
    Exits(i32),
    /// 読み込みが終わらない。
    Loads,
    /// つながるが、答えない。
    Mute,
    /// 答え始めるが、少しずつで、いつまでも終わらない。
    Drips,
}

/// 終わったことを、1 度だけ知らせる。
#[derive(Clone)]
struct Ending(Arc<Mutex<Option<Ended>>>);

impl Ending {
    fn tell(&self, code: Option<i32>) {
        if let Some(ended) = self.0.lock().expect("ended").take() {
            ended(code);
        }
    }
}

/// 起こされたもの。
pub struct Started {
    pub launch: Launch,
    ended: Ending,
    is_stopped: Arc<AtomicBool>,
}

impl Started {
    pub fn is_stopped(&self) -> bool {
        self.is_stopped.load(SeqCst)
    }

    /// 勝手に終わる。
    pub fn exit(&self, code: i32) {
        self.ended.tell(Some(code));
    }

    pub fn is_cpu_only(&self) -> bool {
        self.launch.args.iter().any(|arg| arg == "-ngl")
    }
}

/// 尋ねられたこと。
#[derive(Clone, Debug)]
pub struct Asked {
    pub path: String,
    pub head: String,
    pub body: String,
}

#[derive(Default)]
pub struct Stage {
    pub starts: Mutex<Vec<Start>>,
    pub started: Mutex<Vec<Started>>,
    pub asked: Mutex<Vec<Asked>>,
    /// 途中で切られた問いの数。
    pub dropped: Mutex<usize>,
}

struct Fake(Arc<Stage>);

struct Alive {
    is_stopped: Arc<AtomicBool>,
    ending: Ending,
    start: Start,
}

impl Process for Alive {
    fn hears(&self, _port: u16) -> bool {
        self.start != Start::Robbed
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        self.is_stopped.store(true, SeqCst);
        // 止めたものも、本物と同じに、終わったと知らせてくる
        self.ending.tell(None);
    }
}

impl Launcher for Fake {
    fn launch(&self, launch: &Launch, ended: Ended) -> io::Result<Box<dyn Process>> {
        let mut started = self.0.started.lock().expect("started");
        let start = self.0.starts.lock().expect("starts").get(started.len()).copied().unwrap_or(Start::Works);
        let is_stopped = Arc::new(AtomicBool::new(false));
        let ended = Ending(Arc::new(Mutex::new(Some(ended))));
        match start {
            Start::Missing => {}
            Start::Exits(code) => ended.tell(Some(code)),
            start => {
                let at = launch.args.iter().position(|arg| arg == "--port").expect("--port");
                let port: u16 = launch.args[at + 1].to_string_lossy().parse().expect("port");
                let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
                let key =
                    launch.env.iter().find(|(name, _)| *name == "LLAMA_API_KEY").expect("key").1.clone();
                listen(&self.0, listener, Some(key), start);
            }
        }
        let ending = ended.clone();
        started.push(Started { launch: launch.clone(), ended, is_stopped: is_stopped.clone() });
        if start == Start::Missing {
            return Err(io::Error::other("no such file"));
        }
        Ok(Box::new(Alive { is_stopped, ending, start }))
    }
}

/// サーバーとして答える。使う人のサーバーを演じるなら、`key` は無い。
pub fn listen(stage: &Arc<Stage>, listener: TcpListener, key: Option<String>, start: Start) {
    let stage = stage.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (stage, key) = (stage.clone(), key.clone());
            // 途中で切られるのは、よくあること
            thread::spawn(move || _ = answer(&stage, stream, key.as_deref(), start));
        }
    });
}

fn answer(stage: &Stage, mut stream: TcpStream, key: Option<&str>, start: Start) -> io::Result<()> {
    let mut bytes = Vec::new();
    let head_end = loop {
        let mut chunk = [0; 4096];
        let len = stream.read(&mut chunk)?;
        if len == 0 {
            return Ok(());
        }
        bytes.extend(&chunk[..len]);
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let head = String::from_utf8_lossy(&bytes[..head_end]).into_owned();
    let size = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")?.parse().ok()).unwrap_or(0);
    let mut body = bytes[head_end..].to_vec();
    let have = body.len();
    body.resize(size, 0);
    stream.read_exact(&mut body[have..])?;
    let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
    let body = String::from_utf8_lossy(&body).into_owned();
    stage.asked.lock().expect("asked").push(Asked {
        path: path.clone(),
        head: head.clone(),
        body: body.clone(),
    });

    if start == Start::Mute {
        // 相手が諦めるまで
        return stream.read(&mut [0; 1]).map(|_| ());
    }
    if start == Start::Drips {
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 999999999\r\n\r\n")?;
        loop {
            stream.write_all(b" ")?;
            thread::sleep(Duration::from_millis(5));
        }
    }
    let is_allowed = key.is_none_or(|key| head.contains(&format!("Authorization: Bearer {key}\r\n")));
    let asked: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    let mut whole = |status: &str, body: &str| {
        write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    };
    match &*path {
        "/health" if start == Start::Loads => whole("503 Service Unavailable", "{}"),
        "/health" => whole("200 OK", "{}"),
        _ if !is_allowed => whole("401 Unauthorized", "{}"),
        "/props" => whole(
            "200 OK",
            r#"{"model_path":"plamo-3-translate","default_generation_settings":{"n_ctx":4096}}"#,
        ),
        "/tokenize" if body.contains("STUCK") => stream.read(&mut [0; 1]).map(|_| ()),
        // 1 文字を 1 つに数える
        "/tokenize" => {
            let count = asked["content"].as_str().unwrap_or_default().chars().count();
            whole("200 OK", &serde_json::json!({ "tokens": vec![1; count] }).to_string())
        }
        "/completion" => complete(stage, &mut stream, asked["prompt"].as_str().unwrap_or_default()),
        _ => whole("404 Not Found", "{}"),
    }
}

/// 最後の片を `[…]` で囲んで、塊に分けて返す。片に決まった語があれば、そのとおりにふるまう。
fn complete(stage: &Stage, stream: &mut TcpStream, prompt: &str) -> io::Result<()> {
    let text = prompt.rsplit("input<|plamo:msg|>").next().unwrap_or_default();
    let text = text.split("<|plamo:tag|>").next().unwrap_or_default();
    if text.contains("REFUSED") {
        let body = r#"{"error":{"message":"out of memory"}}"#;
        return write!(stream, "HTTP/1.1 500 Oops\r\nContent-Length: {}\r\n\r\n{body}", body.len());
    }
    if text.contains("MOVED") {
        return write!(
            stream,
            "HTTP/1.1 302 Found\r\nLocation: http://example.com/\r\nContent-Length: 0\r\n\r\n"
        );
    }
    write!(stream, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")?;
    let mut say = |json: serde_json::Value| {
        let line = format!("data: {json}\n\n");
        write!(stream, "{:x}\r\n{line}\r\n", line.len()).and_then(|()| stream.flush())
    };
    if text.contains("EMPTY") {
        return say(serde_json::json!({ "content": " ", "stop": true, "stop_type": "eos" }));
    }
    let begun = say(serde_json::json!({ "content": "[", "stop": false }));
    if text.contains("HANG") {
        // 切られるまで黙る。上の塊を書き終える前に切られることもある
        let end = begun.and_then(|()| stream.read(&mut [0; 1]));
        *stage.dropped.lock().expect("dropped") += 1;
        return end.map(|_| ());
    }
    begun?;
    if text.contains("SNAP") {
        return Ok(());
    }
    if text.contains("BROKEN") {
        say(serde_json::json!({ "error": { "message": "out of memory" } }))?;
        return say(serde_json::json!({ "content": "", "stop": true, "stop_type": "eos" }));
    }
    if text.contains("EXTRA") {
        let line = |json: serde_json::Value| format!("data: {json}\n\n");
        let end = line(serde_json::json!({ "content": "EXTRA", "stop": true, "stop_type": "eos" }));
        let all = end + &line(serde_json::json!({ "content": "x", "stop": false }));
        return write!(stream, "{:x}\r\n{all}\r\n0\r\n\r\n", all.len());
    }
    if text.contains("QUIET") {
        return write!(stream, "0\r\n\r\n");
    }
    if text.contains("DIE") {
        stage.started.lock().expect("started").last().expect("running").exit(3);
        thread::sleep(Duration::from_millis(200));
        return Ok(());
    }
    let stop = if text.contains("LONG") { "limit" } else { "eos" };
    say(serde_json::json!({ "content": format!("{text}] "), "stop": false }))?;
    say(serde_json::json!({ "content": "", "stop": true, "stop_type": stop }))
}

/// 動いている仕事と、その相手。
pub struct Run {
    pub stage: Arc<Stage>,
    pub control: Arc<Control>,
    replies: Receiver<(Reply, bool)>,
    home: TempDir,
    asked: u64,
}

/// 待ち時間を、試験が待てる長さにしたもの。固まったことを確かめるもの以外は、長いまま。
pub fn patience() -> Patience {
    Patience {
        start: LIMIT,
        stall: LIMIT,
        per_gigabyte: Duration::ZERO,
        call: LIMIT,
        poll: Duration::from_millis(1),
        first: LIMIT,
        idle: LIMIT,
        flush: Duration::ZERO,
    }
}

impl Run {
    pub fn new(starts: &[Start]) -> Self {
        Self::with(starts, patience())
    }

    pub fn with(starts: &[Start], patience: Patience) -> Self {
        let home = tempfile::tempdir().expect("home");
        let (control, stage) = (Arc::new(Control::default()), Arc::new(Stage::default()));
        starts.clone_into(&mut stage.starts.lock().expect("starts"));
        let (sender, replies) = channel();
        let (dir, heard, fake) = (home.path().to_owned(), control.clone(), Fake(stage.clone()));
        thread::spawn(move || {
            serve(&dir, &fake, patience, &heard, |reply, done| _ = sender.send((reply, done)));
        });
        let run = Self { stage, control, replies, home, asked: 0 };
        for kind in ["vulkan", "cpu"] {
            run.write(&format!("translate/engine/b12110/win32-x64-{kind}/llama-server.exe"), "MZ");
        }
        run.write(&format!("translate/models/{MODEL}/m.gguf"), "model");
        let gpu = run.path("translate/engine/b12110/win32-x64-vulkan/llama-server.exe");
        let devices = serde_json::json!({ format!("b12110:{}", gpu.display()): ["GPU"] });
        run.known(&serde_json::json!({
            "source": "fetched",
            "installed": { MODEL: { "bytes": 5 } },
            "devices": devices,
        }));
        run
    }

    pub fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.home.path().join("elecdex"), |path, part| path.join(part))
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        fs::write(path, text).expect("write");
    }

    pub fn known(&self, json: &serde_json::Value) {
        self.write("translate/engine.json", &json.to_string());
    }

    /// 頼んで、番号を返す。
    pub fn ask(&mut self, text: &str) -> u64 {
        self.asked += 1;
        let target = Language::find("en").expect("en");
        let job = Job { text: text.into(), target, style: None };
        self.control.tell(Tell::Translation(Order::Translate(self.asked, job)));
        self.asked
    }

    pub fn cancel(&self, id: u64) {
        self.control.tell(Tell::Translation(Order::Cancel(id)));
    }

    /// `limit` までに届いた知らせ。
    pub fn next_within(&self, limit: Duration) -> Option<Reply> {
        self.replies.recv_timeout(limit).ok().map(|(reply, _)| reply)
    }

    /// 次に起きたこと。仕事が終わっていれば `None`。
    pub fn next(&self) -> Option<Vec<Report>> {
        match self.replies.recv_timeout(LIMIT).expect("a reply") {
            (Reply::Translation(reports), false) => Some(reports),
            (Reply::Ended(Ok(())), true) => None,
            other => panic!("{other:?}"),
        }
    }

    /// `id` に、`event` が起きるまで待つ。
    pub fn until(&self, id: u64, event: impl Fn(&Event) -> bool) {
        while !self.next().expect("still running").iter().any(|r| r.job == id && event(&r.event)) {}
    }

    /// `id` が終わるまで待つ。
    pub fn finish(&self, id: u64) -> Result<Translation, String> {
        loop {
            for Report { job, event } in self.next().expect("still running") {
                match event {
                    Event::Finished(how) if job == id => return how,
                    Event::Finished(_) => panic!("{job} は、もう待っていない"),
                    _ => {}
                }
            }
        }
    }

    /// 頼んで、終わるまで待つ。
    pub fn translate(&mut self, text: &str) -> Result<String, String> {
        let id = self.ask(text);
        self.finish(id).map(|done| done.text)
    }

    /// 仕事が終わるまで待つ。
    pub fn end(&self) {
        while self.next().is_some() {}
    }

    /// 起こしたものが、止めてあるか。古い順。
    pub fn stopped(&self) -> Vec<bool> {
        self.stage.started.lock().expect("started").iter().map(Started::is_stopped).collect()
    }

    /// 尋ねられた本文のうち、`path` へのもの。
    pub fn asked(&self, path: &str) -> Vec<Asked> {
        self.stage.asked.lock().expect("asked").iter().filter(|a| a.path == path).cloned().collect()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.control.stop();
    }
}
