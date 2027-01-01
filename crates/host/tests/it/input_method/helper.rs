//! helper が思ったとおりに動かないとき。決めた返事を順に言うだけのプログラムを、helper の代わりに使う。

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use constants::input_method::{KEY_TIMEOUT, STARTUP_TIMEOUT};
use editor::Reply;
use host::input_method::lookup::{Place, run};
use host::input_method::{Engine, Mozc};
use host::process::control::Control;
use tempfile::TempDir;

/// 同梱のもののように、できることを挙げる。
const GREETING: Step = Say("((mozc-emacs-helper . t)(send-command . (undo)))");
/// 本家のものと、古いもの。
const SHORT: Step = Say("((mozc-emacs-helper . t)(version . \"1\"))");
const SESSION: Step = Say("((emacs-event-id . 1)(emacs-session-id . 7)(output . ((id . \"7\"))))");
const KEY: Step = Say("((emacs-event-id . 2)(emacs-session-id . 7)(output . ((id . \"7\"))))");
const TYPED: Step = Say("((emacs-event-id . 3)(emacs-session-id . 7)(output . ((consumed . t))))");

/// 代わりのプログラムがすること。
#[derive(Clone, Copy)]
enum Step {
    Say(&'static str),
    /// 1 行を待つ。
    Hear,
    /// 最後に聞いた行を、学習を置くフォルダの `heard` に書く。
    Note,
    Sleep(u64),
    /// 学習を置くフォルダに、空のファイルを作る。
    Make(&'static str),
    /// 引数で言われたフォルダに、空のファイルを作る。
    MakeAsTold(&'static str),
    /// Linux で、環境の言う設定の場所に、空のファイルを作る。
    MakeBySystem(&'static str),
    /// 出力の口をつかんだままの子を、5 秒だけ残す。
    LeaveOne,
}
use Step::{Hear, LeaveOne, Make, MakeAsTold, MakeBySystem, Note, Say, Sleep};

/// `steps` だけをして終わる helper を、`name` というフォルダで起動する。
fn start_in(name: &str, steps: &[Step]) -> (TempDir, io::Result<Mozc>) {
    start_until(name, steps, &|_| false)
}

/// `is_stopped` には、学習を置くフォルダを見せる。
fn start_until(
    name: &str,
    steps: &[Step],
    is_stopped: &dyn Fn(&Path) -> bool,
) -> (TempDir, io::Result<Mozc>) {
    let dir = tempfile::tempdir().expect("dir");
    let profile = dir.path().join(name);
    let program = written(dir.path(), &profile, steps);
    let started = Mozc::start_typing(&program, &profile, &|| is_stopped(&profile));
    (dir, started)
}

/// `steps` だけをして終わるプログラムを `dir` に置く。`profile` は、学習を置くフォルダ。
fn written(dir: &Path, profile: &Path, steps: &[Step]) -> PathBuf {
    let line = |step: &Step| {
        if cfg!(windows) {
            return match step {
                Say(reply) => format!("@echo {reply}\r\n"),
                Hear => "@set /p heard=\r\n".into(),
                Note => format!("@echo %heard%>\"{}\"\r\n", profile.join("heard").display()),
                Sleep(seconds) => format!("@ping -n {} 127.0.0.1 >nul <nul\r\n", seconds + 1),
                Make(file) => format!("@type nul >\"{}\"\r\n", profile.join(file).display()),
                MakeAsTold(file) => {
                    format!("@set told=%~2\r\n@type nul >\"%told:~14%\\{file}\"\r\n")
                }
                MakeBySystem(_) => String::new(),
                LeaveOne => "@start /b /d \"%SystemRoot%\" cmd /c \"ping -n 6 127.0.0.1 >nul\"\r\n".into(),
            };
        }
        match step {
            Say(reply) => format!("echo '{reply}'\n"),
            Hear => "read -r heard\n".into(),
            Note => format!("echo \"$heard\" >'{}'\n", profile.join("heard").display()),
            Sleep(seconds) => format!("sleep {seconds}\n"),
            Make(file) => format!(": >'{}'\n", profile.join(file).display()),
            MakeAsTold(file) => format!(": >\"${{2#*=}}/{file}\"\n"),
            LeaveOne => "exec 3<&0; sleep 5 <&3 &\n".into(),
            // 本物と同じに、ホームに昔ながらのフォルダがあればそれを使い、親のフォルダまでは作らない
            MakeBySystem(file) => format!(
                "place=\"$HOME/.mozc\"; [ -d \"$place\" ] || place=\"$XDG_CONFIG_HOME/mozc\"\n\
                 mkdir \"$place\"; : >\"$place/{file}\"\n"
            ),
        }
    };
    let script: String = steps.iter().map(line).collect();
    let head = if cfg!(windows) { "" } else { "#!/bin/sh\n" };
    crate::preview::program(dir, "helper", &format!("{head}{script}"))
}

fn refusal(name: &str, steps: &[Step]) -> String {
    start_in(name, steps).1.expect_err("refused").to_string()
}

/// 本家の helper は、初めの打鍵で mozc_server を起こすので、その 1 打だけが遅い。打った人を待たせずに、起動のうちに済ませる。
#[test]
fn a_slow_first_key_is_waited_for_before_typing() {
    let pause = KEY_TIMEOUT + Duration::from_secs(1);
    assert!(pause < STARTUP_TIMEOUT);
    let steps = [GREETING, Make("segment.db"), Hear, SESSION, Hear, Sleep(pause.as_secs()), KEY, Hear, TYPED];
    let begun = Instant::now();
    let (_dir, started) = start_in("mozc", &steps);
    let mut mozc = started.expect("start");
    assert!(begun.elapsed() >= KEY_TIMEOUT, "試験が遅さを作れていない: {:?}", begun.elapsed());
    assert!(mozc.send("97").expect("reply").consumed);
}

/// セッションを作れたと答えても、mozc_server が起きなければ、打てない。わけも伝える。
#[test]
fn a_helper_that_cannot_type_is_not_ready() {
    let ends = [
        ("((error . session-error)(message . \"Session failed\"))", "Session failed"),
        ("((emacs-event-id . 2)(output . ((error-code . session-failure))))", "session-failure"),
        ("((emacs-event-id . 9)(output . ((id . \"7\"))))", "unexpected answer"),
    ];
    for (reply, why) in ends {
        let told = refusal("mozc", &[GREETING, Make("segment.db"), Hear, SESSION, Hear, Say(reply)]);
        assert!(told.contains(why), "{told}");
    }
    let told = refusal("mozc", &[GREETING, Hear, Say("((error . wrong)(message . \"No session\"))")]);
    assert!(told.contains("No session"), "{told}");
}

/// 起動を終える前の 1 打を待つ間でも、止められたら、すぐにやめる。
#[test]
fn waiting_for_the_first_key_is_given_up_when_stopped() {
    let steps = [GREETING, Make("segment.db"), Hear, SESSION, Hear, Note, Hear];
    let begun = Instant::now();
    let (_dir, started) = start_until("mozc", &steps, &|profile| profile.join("heard").exists());
    assert_eq!(started.expect_err("stopped").kind(), io::ErrorKind::Interrupted);
    assert!(begun.elapsed() < STARTUP_TIMEOUT, "{:?}", begun.elapsed());
}

/// mozc_server は、helper から引き継いだ口をつかんだまま残る。口が閉じるのを待つと、helper が落ちたことに気付くまで画面が止まる。
#[test]
fn a_helper_that_has_gone_is_noticed_though_its_output_stays_open() {
    let steps = [GREETING, Make("segment.db"), Hear, SESSION, Hear, LeaveOne, KEY];
    let (_dir, started) = start_in("mozc", &steps);
    let mut mozc = started.expect("start");
    // 終わったプロセスに書けば、それだけで分かる。まだ書けるうちは、返事を待つことになる
    let why = mozc.send("97").expect_err("gone").to_string();
    assert!(!why.contains("did not answer"), "{why}");
}

/// 本家の helper は `--profile_dir` を黙って捨て、使う人のふだんの学習と辞書を使う。分かったら、1 打も送らずに断る。
#[test]
fn a_helper_that_uses_another_folder_is_refused() {
    let why =
        if cfg!(target_os = "linux") { "must be named \"mozc\"" } else { "does not keep to the folder" };
    let refused = |steps: &[Step]| {
        let (dir, started) = start_in("learned", steps);
        let told = started.expect_err("refused").to_string();
        assert!(told.contains(why), "{told}");
        let heard = std::fs::read_to_string(dir.path().join("learned/heard")).expect("heard");
        assert!(heard.contains("DeleteSession"), "{heard}");
    };
    refused(&[GREETING, Hear, SESSION, Hear, Note]);
    // ほかの helper が残した印があっても、だまされない
    refused(&[Make("segment.db"), SHORT, Hear, SESSION, Hear, Note]);
}

/// 検索の候補には使わない。起動し直しても変わらないので、勧めない。
#[test]
fn a_helper_that_does_not_keep_to_the_folder_looks_nothing_up() {
    let dir = tempfile::tempdir().expect("dir");
    let program = written(dir.path(), dir.path(), &[SHORT, Hear, SESSION, Hear, Note]);
    let (sender, replies) = std::sync::mpsc::channel();
    let place = Place { helper: &program, profile: &dir.path().join("mozc"), home: dir.path() };
    run(&place, crate::LIMIT, &Control::default(), |reply, _| sender.send(reply).expect("open"));
    let ended: Vec<_> = replies.try_iter().collect();
    assert!(
        matches!(&ended[..], [Reply::Ended(Err(why))] if why == "this Mozc helper is only for typing"),
        "{ended:?}"
    );
    let heard = std::fs::read_to_string(dir.path().join("heard")).expect("heard");
    assert!(heard.contains("DeleteSession"), "{heard}");
}

/// できることを挙げない古い helper でも、フォルダを守れば使える。確かめた跡は残さない。
#[test]
fn an_old_helper_that_keeps_to_the_folder_is_used() {
    let (dir, started) = start_in("learned", &[SHORT, MakeAsTold("segment.db"), Hear, SESSION, Hear, KEY]);
    assert!(started.is_ok(), "{started:?}");
    assert_eq!(std::fs::read_dir(dir.path().join("learned")).expect("dir").count(), 1);
}

/// Linux では、本家の helper にも、環境で専用のフォルダを使わせる。決められるのは `mozc` の上のフォルダまで。
#[test]
fn the_environment_names_the_folder_on_linux() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let steps = [SHORT, Hear, SESSION, Hear, MakeBySystem(".session.ipc"), KEY];
    let (dir, started) = start_in("mozc", &steps);
    assert!(started.is_ok() && dir.path().join("mozc/.session.ipc").exists(), "{started:?}");
    // 専用のフォルダの隣に、使う人のふだんのものがある
    let dir = tempfile::tempdir().expect("dir");
    let (profile, usual) = (dir.path().join("mozc"), dir.path().join(".mozc"));
    std::fs::create_dir(&usual).expect("usual");
    let started = Mozc::start_typing(&written(dir.path(), &profile, &steps), &profile, &|| false);
    assert!(started.is_ok() && profile.join(".session.ipc").exists(), "{started:?}");
    assert_eq!(std::fs::read_dir(&usual).expect("usual").count(), 0);
    let (_dir, started) = start_in("mozc", &[SHORT, Hear, SESSION, Hear, KEY]);
    assert!(started.expect_err("refused").to_string().contains("does not keep to the folder"));
}
