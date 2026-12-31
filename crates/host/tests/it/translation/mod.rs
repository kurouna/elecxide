//! 元: elecxzy `electron/main/TranslateService.test.ts`。

mod fake;
mod real;

use std::ffi::OsString;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

use host::translation::{Patience, command};
use plamo::elecdex::{Attempt, Engine};
use translate::Event;

use crate::LIMIT;
use fake::{MODEL, Run, Start, listen, patience};

/// 固まったとみなすまでの、短い時間。
const SHORT: Duration = Duration::from_millis(100);

#[test]
fn text_is_translated_by_an_engine_of_our_own() {
    let mut run = Run::new(&[]);
    let id = run.ask("One.\n\n<|plamo:tag|>");
    let (mut events, mut text) = (Vec::new(), String::new());
    let done = loop {
        let reports = run.next().expect("running");
        assert!(reports.iter().all(|r| r.job == id));
        events.extend(reports.into_iter().map(|r| r.event));
        if let Some(Event::Finished(how)) = events.last() {
            break how.clone().expect("translated");
        }
    };
    assert_eq!(done.text, "[One.]\n\n[<|plamo:tag|>]");
    assert_eq!(events[..2], [Event::Starting, Event::Progress { done: 0, total: 2 }]);
    events.iter().for_each(|e| {
        if let Event::Text(part) = e {
            text += part
        }
    });
    assert_eq!(text, done.text, "流れるものと、終わりに渡るものは同じ");
}

#[test]
fn only_those_who_know_the_key_are_answered() {
    let mut run = Run::new(&[]);
    run.translate("One.").expect("translated");
    let started = run.stage.started.lock().expect("started");
    let env = &started[0].launch.env;
    let (_, key) = env.iter().find(|(name, _)| *name == "LLAMA_API_KEY").expect("key");
    assert!(key.len() == 48 && key.bytes().all(|b| b.is_ascii_hexdigit()), "{}", key.len());
    // ほかのプロセスから読める所には出さない
    assert!(!started[0].launch.args.iter().any(|arg| arg.to_string_lossy().contains(key.as_str())));
    for asked in run.asked("/completion") {
        assert!(asked.head.contains(&format!("Authorization: Bearer {key}\r\n")));
    }
    // 相手が誰か分からないうちは、教えない
    let health = run.asked("/health");
    assert!(!health.is_empty() && health.iter().all(|asked| !asked.head.contains("Authorization")));
}

/// 設定が読めなくなったら、前のエンジンを使わないまま残さない。
#[test]
fn an_engine_no_longer_chosen_is_stopped() {
    let mut run = Run::new(&[]);
    run.translate("One.").expect("translated");
    run.write("translate/engine.json", "{");
    assert!(run.translate("Two.").is_err());
    run.end();
    assert_eq!(run.stopped(), [true]);
}

/// 終わりの印と同じ塊に何か続いていても、訳文にしない。
#[test]
fn nothing_after_the_end_is_translated_text() {
    let mut run = Run::new(&[]);
    assert_eq!(run.translate("EXTRA"), Ok("[EXTRA".into()));
}

#[test]
fn every_engine_has_its_own_key() {
    let mut run = Run::new(&[Start::Exits(1)]);
    run.translate("One.").expect("translated");
    let started = run.stage.started.lock().expect("started");
    assert_ne!(started[0].launch.env[0], started[1].launch.env[0]);
}

#[test]
fn an_engine_is_kept_until_the_choice_changes() {
    let mut run = Run::new(&[]);
    run.translate("One.").expect("translated");
    let id = run.ask("Two.");
    let first = run.next().expect("running");
    assert_eq!(first[0].event, Event::Progress { done: 0, total: 1 }, "起きているものは、起こさない");
    run.finish(id).expect("translated");
    assert_eq!(run.stopped(), [false]);

    run.write("settings.json", r#"{"translate":{"ctx":4096}}"#);
    run.translate("Three.").expect("translated");
    assert_eq!(run.stopped(), [true, false]);
}

/// 止めたエンジンの終わった知らせを、使う人のサーバーのものと取り違えない。
#[test]
fn the_choice_can_change_to_a_server_of_the_user() {
    let mut run = Run::new(&[]);
    run.translate("One.").expect("translated");
    external(&run, None);
    assert_eq!(run.translate("Two."), Ok("[Two.]".into()));
    assert_eq!(run.stopped(), [true]);
}

/// 訳の途中の失敗は、理由を伝える。欠けたものを訳文にしない。
#[test]
fn a_failure_in_the_middle_is_told() {
    let mut run = Run::new(&[]);
    let failed = run.translate("BROKEN");
    assert_eq!(failed, Err("elecdex TRANSLATE server returned out of memory".into()));
}

#[test]
fn a_dead_engine_is_replaced() {
    let mut run = Run::new(&[]);
    let failed = run.translate("DIE");
    assert_eq!(failed, Err("elecdex TRANSLATE engine exited (code 3)".into()));
    // 終わったときに、仕事も用が無くなって終わることがある。残っていれば、起こし直す
    run.end();
    assert_eq!(run.stopped(), [true]);
}

#[test]
fn an_engine_that_dies_while_unused_ends_the_task() {
    let mut run = Run::new(&[]);
    run.translate("One.").expect("translated");
    run.stage.started.lock().expect("started")[0].exit(0);
    run.end();
}

#[test]
fn the_cpu_is_used_when_the_gpu_fails() {
    for start in [Start::Exits(1), Start::Missing] {
        let mut run = Run::new(&[start]);
        assert_eq!(run.translate("One."), Ok("[One.]".into()));
        let started = run.stage.started.lock().expect("started");
        assert_eq!(started.iter().map(|s| s.is_cpu_only()).collect::<Vec<_>>(), [false, true]);
    }
}

#[test]
fn the_last_reason_is_told_when_nothing_starts() {
    for (start, why) in [(Start::Exits(7), "exited (code 7)"), (Start::Missing, "no such file")] {
        let mut run = Run::new(&[start, start]);
        let failed = run.translate("One.");
        assert_eq!(failed, Err(format!("elecdex TRANSLATE engine failed to start: {why}")));
        run.end();
    }
}

/// ポートを先に取ったものが、起きたふりをしても、合い言葉も本文も渡さない。
#[test]
fn a_thief_of_the_port_learns_nothing() {
    let mut run = Run::new(&[Start::Robbed, Start::Robbed]);
    let failed = run.translate("One.");
    let why = "elecdex TRANSLATE engine failed to start: another program took its port";
    assert_eq!(failed, Err(why.into()));
    assert_eq!(run.stopped(), [true, true]);
    let asked = run.stage.asked.lock().expect("asked");
    assert!(!asked.is_empty());
    for asked in asked.iter() {
        assert_eq!((asked.path.as_str(), asked.body.as_str()), ("/health", ""));
        assert!(!asked.head.contains("Authorization"), "{}", asked.head);
    }
}

#[test]
fn loading_does_not_go_on_forever() {
    for start in [Start::Loads, Start::Mute, Start::Drips] {
        let patience = Patience { start: SHORT, call: SHORT, ..patience() };
        let mut run = Run::with(&[start, start], patience);
        let failed = run.translate("One.");
        let why = "elecdex TRANSLATE engine failed to start: timed out while loading the model";
        assert_eq!(failed, Err(why.into()));
        assert_eq!(run.stopped(), [true, true]);
    }
}

/// 頼みが遅れて届いても、待っている。エンジンの答えを待つ時間とは、別のもの。
#[test]
fn the_first_order_may_come_late() {
    let run = Run::with(&[], Patience { call: SHORT, ..patience() });
    std::thread::sleep(SHORT * 3);
    assert!(run.next_within(Duration::ZERO).is_none(), "頼まれる前に終わった");
    run.control.stop();
    run.end();

    // それでも、来ない頼みをいつまでも待たない
    let run = Run::with(&[], Patience { first: SHORT, ..patience() });
    run.end();
    assert_eq!(run.stopped(), [] as [bool; 0], "何も起こしていない");
}

#[test]
fn canceling_while_it_starts_stops_the_engine() {
    let mut run = Run::new(&[Start::Loads]);
    let id = run.ask("One.");
    run.until(id, |e| *e == Event::Starting);
    crate::wait_until("起きたかの問い", || !run.asked("/health").is_empty());
    run.cancel(id);
    // 残すエンジンが無いので、仕事も終わる
    run.end();
    assert_eq!(run.stopped(), [true]);
}

#[test]
fn canceling_a_translation_keeps_the_engine() {
    let mut run = Run::new(&[]);
    let id = run.ask("HANG");
    run.until(id, |e| *e == Event::Text("[".into()));
    run.cancel(id);
    assert_eq!(run.translate("Two."), Ok("[Two.]".into()));
    assert_eq!(run.stopped(), [false]);
    // 訳すのも、やめさせてある
    crate::wait_until("切れた問い", || *run.stage.dropped.lock().expect("dropped") > 0);
}

#[test]
fn a_new_job_replaces_the_old_ones() {
    let mut run = Run::new(&[]);
    let first = run.ask("HANG");
    run.until(first, |e| *e == Event::Text("[".into()));
    run.ask("Two.");
    let third = run.ask("Three.");
    // 後から来たものだけが、訳し終わる
    let mut done = Vec::new();
    while !done.contains(&third) {
        let reports = run.next().expect("running");
        done.extend(reports.iter().filter(|r| matches!(r.event, Event::Finished(_))).map(|r| r.job));
    }
    assert!(!done.contains(&first), "{done:?}");
    assert_eq!(run.stopped(), [false]);
}

#[test]
fn an_old_cancel_does_not_stop_a_new_job() {
    let mut run = Run::new(&[]);
    let old = run.ask("One.");
    run.finish(old).expect("translated");
    let new = run.ask("Two.");
    run.cancel(old);
    assert!(run.finish(new).is_ok());
}

#[test]
fn stopping_the_task_stops_the_engine() {
    for text in ["HANG", "One."] {
        let mut run = Run::new(&[]);
        let id = run.ask(text);
        run.until(id, |e| matches!(e, Event::Text(_)));
        run.control.stop();
        run.end();
        assert_eq!(run.stopped(), [true]);
        // 後始末まで済んでいるので、待たない
        assert!(run.control.wait(Instant::now() + LIMIT));
    }
}

#[test]
fn an_unused_engine_is_stopped() {
    let mut run = Run::with(&[], Patience { idle: SHORT, ..patience() });
    run.translate("One.").expect("translated");
    run.end();
    assert_eq!(run.stopped(), [true]);
}

#[test]
fn a_silent_engine_is_stopped() {
    for text in ["HANG", "STUCK"] {
        let mut run = Run::with(&[], Patience { stall: SHORT, ..patience() });
        assert_eq!(run.translate(text), Err("elecdex TRANSLATE engine stopped responding".into()));
        run.end();
        assert_eq!(run.stopped(), [true]);
    }
}

#[test]
fn half_a_translation_is_not_a_translation() {
    // 途中で切れても、終わりの印を付けずに答え終えても
    for text in ["SNAP", "QUIET"] {
        let mut run = Run::new(&[]);
        let why = "elecdex TRANSLATE server closed the connection before the translation finished";
        assert_eq!(run.translate(text), Err(why.into()));
    }
}

#[test]
fn a_refusal_is_told_and_a_redirect_is_not_followed() {
    let mut run = Run::new(&[]);
    let failed = run.translate("REFUSED");
    assert_eq!(failed, Err("elecdex TRANSLATE server returned HTTP 500: out of memory".into()));
    assert_eq!(run.translate("MOVED"), Err("elecdex TRANSLATE server returned HTTP 302".into()));
    // 断っただけなら、使い続ける
    assert_eq!(run.translate("One."), Ok("[One.]".into()));
    assert_eq!(run.stopped(), [false]);
}

#[test]
fn what_was_lost_is_counted() {
    let mut run = Run::new(&[]);
    let id = run.ask("A LONG one.\n\nEMPTY");
    let done = run.finish(id).expect("translated");
    assert_eq!((&*done.text, done.is_cut, done.untranslated), ("[A LONG one.]\n\nEMPTY", true, 1));
}

#[test]
fn special_spellings_come_back_as_they_were() {
    let mut run = Run::new(&[]);
    assert_eq!(run.translate("a <|plamo:tag|> b"), Ok("[a <|plamo:tag|> b]".into()));
}

#[test]
fn earlier_blocks_go_along_only_while_they_fit() {
    let mut run = Run::new(&[]);
    run.write("settings.json", r#"{"translate":{"ctx":512}}"#);
    let blocks = ["a".repeat(150), "b".repeat(150)].join("\n\n");
    run.translate(&blocks).expect("translated");
    let sent = run.asked("/completion");
    assert!(sent.iter().all(|asked| asked.body.matches("input<|plamo:msg|>").count() == 1), "{sent:?}");
    run.translate("a\n\nb\n\nc").expect("translated");
    let last = run.asked("/completion").pop().expect("asked");
    assert_eq!(last.body.matches("input<|plamo:msg|>").count(), 3);

    let why = "A block is too long for the translation model: split it with blank lines";
    assert_eq!(run.translate(&"a".repeat(600)), Err(why.into()));
}

#[test]
fn nothing_is_started_when_elecdex_is_not_ready() {
    let mut run = Run::new(&[]);
    run.known(&serde_json::json!({ "source": "fetched", "installed": {} }));
    let failed = run.translate("One.");
    let why = "elecdex TRANSLATE is not set up: run SETUP in its TRANSLATE pane";
    assert_eq!(failed, Err(why.into()));
    run.end();
    assert!(run.stopped().is_empty());
}

/// 使う人のサーバー。
fn external(run: &Run, key: Option<&str>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let origin = format!("http://localhost:{}/v1", listener.local_addr().expect("address").port());
    listen(&run.stage, listener, key.map(Into::into), Start::Works);
    run.known(&serde_json::json!({ "source": "external", "external": { "origin": origin } }));
}

#[test]
fn a_server_of_the_user_is_used_without_starting_anything() {
    let mut run = Run::new(&[]);
    external(&run, None);
    let id = run.ask("One.");
    let first = run.next().expect("running");
    assert_eq!(first[0].event, Event::Progress { done: 0, total: 1 });
    assert_eq!(run.finish(id).expect("translated").text, "[One.]");
    assert!(run.stopped().is_empty());
    assert!(run.stage.asked.lock().expect("asked").iter().all(|a| !a.head.contains("Authorization")));
    // 残すエンジンが無いので、終わる
    run.end();
}

#[test]
fn a_server_of_the_user_that_cannot_be_used_is_told() {
    let mut run = Run::new(&[]);
    external(&run, Some("secret"));
    assert!(run.translate("One.").is_err_and(|e| e.ends_with("needs an API key: not supported")));

    let mut run = Run::with(&[], Patience { call: Duration::from_secs(1), ..patience() });
    let free = TcpListener::bind("127.0.0.1:0").expect("bind").local_addr().expect("address");
    let origin = format!("http://{free}");
    run.known(&serde_json::json!({ "source": "external", "external": { "origin": origin } }));
    let why = format!(
        "elecdex TRANSLATE server at http://{free} is not responding: start it or change it in elecdex"
    );
    assert_eq!(run.translate("One."), Err(why));
}

/// 同じ時に届いたものは、まとめて送る。
#[test]
fn small_parts_are_sent_together() {
    let mut run = Run::with(&[], Patience { flush: LIMIT, ..patience() });
    let id = run.ask("One.");
    let sent = AtomicUsize::new(0);
    run.until(id, |e| {
        sent.fetch_add(usize::from(matches!(e, Event::Text(_))), SeqCst);
        matches!(e, Event::Finished(_))
    });
    assert_eq!(sent.load(SeqCst), 1);
}

#[test]
fn files_of_elecdex_are_only_read() {
    let mut run = Run::new(&[]);
    let look = |run: &Run| {
        let mut all: Vec<_> = walk(&run.path("")).collect();
        all.sort();
        all
    };
    let before = look(&run);
    run.translate("One.").expect("translated");
    run.control.stop();
    run.end();
    assert_eq!(look(&run), before);
}

fn walk(
    dir: &std::path::Path,
) -> Box<dyn Iterator<Item = (std::path::PathBuf, Vec<u8>, std::time::SystemTime)>> {
    let entries = std::fs::read_dir(dir).expect("folder").flatten();
    Box::new(entries.flat_map(|entry| {
        let path = entry.path();
        if path.is_dir() {
            return walk(&path);
        }
        let time = entry.metadata().and_then(|m| m.modified()).expect("time");
        Box::new(std::iter::once((path.clone(), std::fs::read(path).expect("file"), time)))
    }))
}

#[test]
fn settings_in_the_environment_are_not_passed_on() {
    let attempt = Attempt { program: "C:/e/llama-server.exe".into(), is_cpu_only: true };
    let engine = Engine { model: "m.gguf".into(), bytes: 1, context: 512, attempts: Vec::new() };
    let names = ["PATH", "LLAMA_ARG_HOST", "llama_api_key_file", "LLAMA_API_KEY"].map(OsString::from);
    let command = command(&engine.launch(&attempt, 1, "k"), names.into_iter());
    let mut env: Vec<_> =
        command.get_envs().map(|(name, value)| (name.to_owned(), value.is_some())).collect();
    env.sort();
    let expected = [
        ("LLAMA_API_KEY", true),
        ("LLAMA_ARG_HOST", false),
        ("LLAMA_ARG_LOAD_MODE", true),
        ("LLAMA_ARG_NO_MMAP", true),
    ];
    let expected = expected.map(|(name, is_set)| (OsString::from(name), is_set));
    assert_eq!(
        env.iter().filter(|(name, _)| name != "llama_api_key_file").cloned().collect::<Vec<_>>(),
        expected
    );
    assert!(env.contains(&("llama_api_key_file".into(), false)) || env.len() == 5);
    // 使う人のフォルダを掴まない
    assert_eq!(command.get_current_dir(), Some("C:/e".as_ref()));
}

#[test]
fn a_model_kept_elsewhere_is_found() {
    let mut run = Run::new(&[]);
    let elsewhere = tempfile::tempdir().expect("folder");
    let models = run.path(&format!("translate/models/{MODEL}"));
    let moved = elsewhere.path().join("m");
    std::fs::rename(&models, &moved).expect("move");
    if !link(&moved, &models) {
        return eprintln!("links cannot be made here; skipped");
    }
    assert_eq!(run.translate("One."), Ok("[One.]".into()));
}

/// フォルダへのリンクを作る。できなければ `false`。
fn link(to: &std::path::Path, at: &std::path::Path) -> bool {
    let mut command = if cfg!(windows) {
        // 権利の要らない方のリンク
        let mut command = std::process::Command::new("cmd");
        command.args(["/c", "mklink", "/J"]).args([at, to]);
        command
    } else {
        let mut command = std::process::Command::new("ln");
        command.arg("-s").args([to, at]);
        command
    };
    command.output().is_ok_and(|o| o.status.success())
}
