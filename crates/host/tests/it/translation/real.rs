//! 本物のエンジン。`ELECXIDE_ELECDEX` に、用意の済んだ elecdex のフォルダを入れたときだけ動かす。
//!
//! elecdex のものは読むだけで、文はここに書いたものだけを訳させる。

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use editor::{Order as Tell, Reply};
use host::process::control::Control;
use host::translation::{Ended, Launcher, OnThisPc, Patience, Process, serve};
use plamo::http::{Request, Response};
use plamo::{Launch, Origin, Prompt};
use serde_json::{Value, json};
use translate::{Event, Job, Language, Order, Passage, Style};

/// モデルの読み込みと、1 つの翻訳を待つ時間。
const LONG: Duration = Duration::from_mins(3);

/// 起こしたものと、終わったことを覚えておく。
struct Watched {
    launches: Arc<Mutex<Vec<Launch>>>,
    exits: Sender<()>,
}

impl Launcher for Watched {
    fn launch(&self, launch: &Launch, ended: Ended) -> io::Result<Box<dyn Process>> {
        let exits = self.exits.clone();
        let process = OnThisPc.launch(
            launch,
            Box::new(move |code| {
                _ = exits.send(());
                ended(code);
            }),
        )?;
        self.launches.lock().expect("launches").push(launch.clone());
        Ok(process)
    }
}

/// 途中で試験が落ちても、エンジンを止める。
struct Running(Arc<Control>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.stop();
    }
}

fn language(code: &str) -> &'static Language {
    Language::find(code).expect("language")
}

/// 訳文と、訳している間に届いたもの。
fn translate(control: &Control, replies: &Receiver<Reply>, id: u64, job: Job) -> (String, String) {
    control.tell(Tell::Translation(Order::Translate(id, job)));
    let mut heard = String::new();
    loop {
        let Reply::Translation(reports) = replies.recv_timeout(LONG).expect("a reply") else {
            panic!("the engine ended")
        };
        for report in reports.into_iter().filter(|r| r.job == id) {
            match report.event {
                Event::Text(text) => heard += &text,
                Event::Finished(done) => return (done.expect("translated").text, heard),
                Event::Starting | Event::Progress { .. } => {}
            }
        }
    }
}

/// モデルに入っているテンプレートで、同じ文字列を組み立てさせる。
fn template(launch: &Launch, passage: &Passage<'_>) -> String {
    let port = launch.args.iter().position(|arg| arg == "--port").expect("--port") + 1;
    let port: u16 = launch.args[port].to_string_lossy().parse().expect("port");
    let key = launch.env.iter().find(|(name, _)| *name == "LLAMA_API_KEY").map(|(_, key)| key.as_str());
    let mut messages = Vec::new();
    for (source, translated) in passage.history {
        messages.push(json!({ "role": "user", "content": source }));
        messages.push(json!({ "role": "assistant", "content": translated }));
    }
    messages.push(json!({ "role": "user", "content": passage.text }));
    let mut choices = json!({ "target_lang": passage.target.code });
    if let Some(style) = passage.style {
        choices["form"] = match style {
            Style::Polite => "polite".into(),
            Style::Plain => "plain".into(),
        };
    }
    let body = json!({ "messages": messages, "chat_template_kwargs": choices }).to_string();
    let origin = Origin::own(port);
    let mut stream = TcpStream::connect(&*origin.addresses).expect("connect");
    stream.set_read_timeout(Some(LONG)).expect("a limit");
    stream
        .write_all(&Request { path: "/apply-template", body: Some(body) }.to_bytes(&origin, key))
        .expect("ask");
    let (mut response, mut answer) = (Response::default(), Vec::new());
    while !response.is_done() {
        let mut chunk = [0; 4096];
        let len = stream.read(&mut chunk).expect("an answer");
        assert_ne!(len, 0, "切れた");
        answer.extend(response.take(&chunk[..len]).expect("HTTP"));
    }
    assert_eq!(response.status(), Some(200));
    let answer: Value = serde_json::from_slice(&answer).expect("JSON");
    answer["prompt"].as_str().expect("prompt").to_owned()
}

#[test]
fn the_real_engine_translates_both_ways_and_leaves_nothing() {
    let Some(elecdex) = std::env::var_os("ELECXIDE_ELECDEX").map(PathBuf::from) else {
        return eprintln!("ELECXIDE_ELECDEX is not set; skipped");
    };
    let home = elecdex.parent().expect("a folder").to_owned();
    let (launches, control) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Control::default()));
    let (sender, replies) = channel();
    let (exits, exited) = channel();
    let (watched, heard) = (Watched { launches: launches.clone(), exits }, control.clone());
    let desk = thread::spawn(move || {
        serve(&home, &watched, Patience::default(), &heard, |reply, _| _ = sender.send(reply));
    });
    let running = Running(control.clone());

    let english = "The weather is nice today.\n\nLet's take a walk in the park.\n";
    let job = Job { text: english.into(), target: language("ja"), style: Some(Style::Polite) };
    let (japanese, streamed) = translate(&control, &replies, 1, job);
    println!("{japanese}");
    assert!(japanese.contains("天気") && japanese.contains("公園"), "{japanese}");
    assert!(japanese.contains("\n\n") && japanese.ends_with('\n'), "段落の形が残る: {japanese:?}");
    assert_eq!(streamed.trim(), japanese.trim());

    let job =
        Job { text: "猫は机の下で眠っています。".into(), target: language("en"), style: None };
    let (back, _) = translate(&control, &replies, 2, job);
    println!("{back}");
    let lower = back.to_lowercase();
    assert!(lower.contains("cat") && lower.contains("sleep"), "{back}");

    // 同じエンジンを使い続ける。GPU 版が落ちて CPU 版になることはある
    let launch = launches.lock().expect("launches").last().cloned().expect("started");
    let history = [("第一文。".to_owned(), "The first sentence.".to_owned())];
    let passage = |text, target, style, history| Passage { text, target: language(target), style, history };
    for passage in [
        passage("Hello <b>world</b>.", "ja", Some(Style::Polite), &[][..]),
        passage("Hello.", "ja", Some(Style::Plain), &[]),
        passage("第二文。", "en", None, &history),
        passage("x\ny", "zh-hans", None, &[]),
        passage("やさしく", "ja-easy", None, &[]),
    ] {
        assert_eq!(Prompt::new(&passage, true).0, template(&launch, &passage), "{}", passage.text);
    }

    drop(running);
    desk.join().expect("the desk");
    // 起こした数だけ、終わる
    for _ in launches.lock().expect("launches").iter() {
        exited.recv_timeout(LONG).expect("the engine is still running");
    }
    assert_eq!(exited.recv_timeout(LONG), Err(RecvTimeoutError::Disconnected));
}
