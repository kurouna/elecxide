//! 設定と状態のファイルの、書き方の違いと傷み。

use std::fs;

use crate::session::{Running, start, start_in};

/// メモ帳や PowerShell が付ける BOM と、PowerShell 5 の標準の UTF-16。
fn as_other_tools_write(json: &str) -> [Vec<u8>; 3] {
    let utf16 = |to_bytes: fn(u16) -> [u8; 2]| json.encode_utf16().flat_map(to_bytes);
    [
        [b"\xEF\xBB\xBF", json.as_bytes()].concat(),
        b"\xFF\xFE".iter().copied().chain(utf16(u16::to_le_bytes)).collect(),
        b"\xFE\xFF".iter().copied().chain(utf16(u16::to_be_bytes)).collect(),
    ]
}

fn start_with_bytes(files: &[(&str, &[u8])]) -> Running {
    let dir = tempfile::tempdir().expect("dir");
    for (name, content) in files {
        fs::write(dir.path().join(name), content).expect("write");
    }
    start_in(dir, &[], Box::new(host::engine_of))
}

fn says(r: &mut Running, words: &str) {
    r.until(words, |s| s.editor().message().is_some_and(|m| m.contains(words)));
}

/// 頼んだ書き込みがすべて済んだ後の中身。
fn kept(r: &mut Running, name: &str) -> String {
    r.end();
    fs::read_to_string(r.dir.path().join(name)).expect("read")
}

#[test]
fn files_written_by_other_tools_are_read() {
    let config = as_other_tools_write(r#"{"tabWidth": 3, "mine": "日本", "showStartupScreen": false}"#);
    let keys = as_other_tools_write(r#"{"C-t": "mark-whole-buffer"}"#);
    for (config, keys) in config.iter().zip(&keys) {
        let mut r = start_with_bytes(&[("config.json", config), ("keybinds.json", keys)]);
        assert_eq!(r.session.editor().settings().tab_width, 3);
        r.keys("a b C-t C-w");
        assert_eq!(r.text(), "");
        r.run("line-number-mode");
        let kept: serde_json::Value = serde_json::from_str(&kept(&mut r, "config.json")).expect("json");
        assert_eq!((&kept["mine"], &kept["lineNumberMode"]), (&"日本".into(), &true.into()));
    }
}

/// 設定を書けなければ、そう言う。替えた設定は、この間だけ効く。
#[cfg(windows)]
#[test]
fn a_config_that_cannot_be_written_is_reported() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut r = start(&[("config.json", "{}")], &[]);
    let held = fs::File::options().read(true).share_mode(1).open(r.dir.path().join("config.json"));
    let held = held.expect("open");
    let was_shown = r.session.editor().settings().line_numbers;
    r.run("line-number-mode");
    let is_shown = |r: &Running| r.session.editor().settings().line_numbers;
    says(&mut r, "config.json: ");
    assert_ne!(is_shown(&r), was_shown);
    drop(held);
    assert!(!kept(&mut r, "config.json").contains("lineNumberMode"));
}

/// 利用者の書いたものは、直せるように残す。読めなかったことは、黙っていない。
#[test]
fn a_config_that_cannot_be_read_is_reported_and_kept() {
    let mut r = start(&[("config.json", "{ oops")], &[]);
    says(&mut r, "config.json: invalid JSON");
    r.run("line-number-mode");
    says(&mut r, "not saved");
    assert_eq!(kept(&mut r, "config.json"), "{ oops");

    let mut r = start(&[("keybinds.json", "{ \"C-t\": ")], &[]);
    says(&mut r, "keybinds.json: ");
    r.keys("a b C-a C-k");
    assert_eq!(r.text(), "", "標準の割り当ては効く");
    assert_eq!(kept(&mut r, "keybinds.json"), "{ \"C-t\": ");

    let japanese = b"{\"theme\": \"\x93\xFA\x96\x7B\x8C\xEA\"}";
    for name in ["config.json", "color-config.json", "keybinds.json"] {
        let mut r = start_with_bytes(&[(name, japanese)]);
        says(&mut r, &format!("{name}: not UTF-8"));
        r.end();
        assert_eq!(fs::read(r.dir.path().join(name)).expect("read"), japanese);
    }

    let dir = tempfile::tempdir().expect("dir");
    fs::create_dir(dir.path().join("keybinds.json")).expect("a folder in its place");
    let mut r = start_in(dir, &[], Box::new(host::engine_of));
    says(&mut r, "keybinds.json: ");
}

/// 状態は編集器だけが書く。傷んでいたら退けて、覚え直す。
#[test]
fn damaged_state_is_put_aside_once() {
    for damaged in [&b"[\"old\"]"[..], b"{\"recentFiles\": ", b"{\"a\": \"\xFF\xFF\"}", b"\0\0\0\0"] {
        let mut r = start_with_bytes(&[("state.json", damaged), ("a.txt", b"one\ntwo\n")]);
        says(&mut r, "state.json was damaged");
        assert_eq!(fs::read(r.dir.path().join("state.damaged.json")).expect("kept"), damaged);
        r.keys("C-x C-f a . t x t Enter");
        r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
        r.keys("C-x r m");
        assert!(kept(&mut r, "state.json").contains("a.txt"), "また覚えられる");

        let Running { dir, .. } = r;
        let mut r = start_in(dir, &[], Box::new(host::engine_of));
        r.session.poll(&mut r.host);
        assert!(!r.session.editor().message().is_some_and(|m| m.contains("damaged")), "2 度は言わない");
    }
}

/// 動いている間に傷んでも、覚え続ける。
#[test]
fn state_damaged_while_running_is_put_aside_too() {
    let mut r = start(&[("a.txt", "one")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    // 開いたことを書き終えるまで待つ。追い越すと、傷を上書きされる
    let state = r.dir.path().join("state.json");
    let limit = std::time::Instant::now() + crate::LIMIT;
    while !state.exists() {
        assert!(std::time::Instant::now() < limit, "書かれない");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    fs::write(&state, "{ oops").expect("write");
    r.keys("C-x r m");
    says(&mut r, "state.json was damaged");
    assert!(kept(&mut r, "state.json").contains("a.txt"));
}

/// 書いて、読んで、使うまで。
#[test]
fn registers_reach_the_next_run() {
    let mut r = start(&[("a.txt", "one\n日本\nthree")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    r.keys("C-n C-f C-x r Space p C-Space C-e C-x r s t C-x 2 C-x r w w");
    assert!(kept(&mut r, "state.json").contains("\"registers\""));

    let Running { dir, .. } = r;
    let mut r = start_in(dir, &[], Box::new(host::engine_of));
    r.keys("C-x r i t C-x r j p");
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    let buffer = r.session.editor().buffer();
    let view = r.session.editor().windows().focused_view();
    assert_eq!(buffer.text().slice(0..view.cursor()), "one\n日");
    r.keys("C-x b * s c r a t c h * Enter");
    assert!(r.text().contains('本'), "{}", r.text());
    r.keys("C-x r j w");
    assert_eq!(r.session.editor().windows().ids().len(), 2);
    assert_eq!(r.session.editor().buffer().name, "a.txt");
}

/// 設定を別の所で管理して、リンクを置く人がいる。
#[test]
fn a_linked_config_stays_a_link() {
    let (dir, far) = (tempfile::tempdir().expect("dir"), tempfile::tempdir().expect("dir"));
    let (link, real) = (dir.path().join("config.json"), far.path().join("mine.json"));
    fs::write(&real, r#"{"showStartupScreen": false}"#).expect("write");
    if !crate::link_file(&link, &real) {
        return;
    }
    let mut r = start_in(dir, &[], Box::new(host::engine_of));
    r.run("line-number-mode");
    assert!(kept(&mut r, "config.json").contains("lineNumberMode"));
    let is_link = |path: &std::path::Path| fs::symlink_metadata(path).expect("metadata").is_symlink();
    assert!(is_link(&r.dir.path().join("config.json")));
    assert!(fs::read_to_string(&real).expect("read").contains("lineNumberMode"));
}

/// 信頼したものの一覧に足すとき、ほかのウィンドウが足したものも、手で書き足したものも消さない。
#[test]
fn what_another_window_trusted_is_kept() {
    let dir = tempfile::tempdir().expect("dir");
    let (mine, other) = (dir.path().join("mine"), dir.path().join("other"));
    fs::create_dir_all(mine.join(".git")).expect("repository");
    fs::write(mine.join("a.txt"), "a").expect("write");
    let config = dir.path().join("config.json");
    fs::write(&config, "{}").expect("write");
    let mut r = start_in(dir, &["mine/a.txt"], Box::new(host::engine_of));
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    // 起動した後に、別のウィンドウが書いた
    fs::write(&config, serde_json::json!({ "gitTrustedRepositories": [other] }).to_string()).expect("write");
    r.run("toggle-git-sidebar");
    r.until("保管庫の様子", |s| {
        let frame = s.frame(&testkit::FakeHost::default());
        frame.windows.iter().any(|w| w.rows.iter().any(|r| r.text.contains("Trust this repository")))
    });
    r.keys("M-> Enter y");
    let kept: serde_json::Value = serde_json::from_str(&kept(&mut r, "config.json")).expect("json");
    let all: Vec<_> = kept["gitTrustedRepositories"].as_array().expect("list").iter().collect();
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(all[0], &serde_json::json!(other));
}

/// 始まるときに、ほかのプログラムが状態をつかんでいることがある。少し待ち、それでも読めなければ、前の中身を消さない。
#[cfg(windows)]
#[test]
fn state_that_cannot_be_read_is_not_lost() {
    use std::os::windows::fs::OpenOptionsExt;
    let old = br#"{"recentFiles": ["C:\\\\old.txt"]}"#;
    for lasts in [false, true] {
        let dir = tempfile::tempdir().expect("dir");
        let state = dir.path().join("state.json");
        fs::write(&state, old).expect("write");
        fs::write(dir.path().join("a.txt"), "one").expect("write");
        let held = fs::File::options().read(true).share_mode(0).open(&state).expect("hold");
        let mut held = Some(held);
        let release = (!lasts).then(|| {
            let held = held.take();
            std::thread::spawn(move || {
                std::thread::sleep(constants::files::BUSY_WAIT);
                drop(held);
            })
        });
        let mut r = start_in(dir, &["a.txt"], Box::new(host::engine_of));
        release.into_iter().for_each(|thread| thread.join().expect("released"));
        r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
        if lasts {
            says(&mut r, "state.json: ");
        }
        drop(held);
        r.keys("C-x r m");
        let kept = kept(&mut r, "state.json");
        assert!(kept.contains("old.txt"), "{lasts}: {kept}");
        assert_eq!(kept.contains("a.txt"), !lasts, "{kept}");
    }
}

/// 始まるときに見つかったことは、渡されたファイルを開いた知らせに埋もれない。
#[test]
fn problems_are_told_after_the_files_are_open() {
    for files in [&["new.txt"][..], &["a.txt", "b.txt"], &[]] {
        let dir = tempfile::tempdir().expect("dir");
        fs::write(dir.path().join("keybinds.json"), "{ oops").expect("write");
        fs::write(dir.path().join("a.txt"), "one").expect("write");
        fs::write(dir.path().join("b.txt"), "two\r\nthree\n").expect("write");
        let mut r = start_in(dir, files, Box::new(host::engine_of));
        let last = files.last().copied();
        r.until("読み込み", |s| {
            last.is_none_or(|last| s.editor().buffer().name == last) && !s.editor().is_opening()
        });
        let told = r.session.editor().message().unwrap_or_default();
        assert!(told.starts_with("keybinds.json: "), "{files:?}: {told}");
    }
}

/// 裏の仕事が 1 つも無くても、見つかったことを伝えに起こす。
#[test]
fn problems_wake_the_screen_by_themselves() {
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("config.json"), r#"{"enablePlugins": false}"#).expect("write");
    fs::write(dir.path().join("keybinds.json"), "{ oops").expect("write");
    let mut r = start_in(dir, &[], Box::new(host::engine_of));
    r.woken.recv_timeout(crate::LIMIT).expect("起こされない");
    assert!(r.session.poll(&mut r.host));
    let told = r.session.editor().message().unwrap_or_default();
    assert!(told.starts_with("keybinds.json: "), "{told}");
}

/// 開き終わるのを待たずにやめても、次に何かが起きるまで黙っていない。
#[test]
fn problems_are_told_when_the_opening_is_given_up() {
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("keybinds.json"), "{ oops").expect("write");
    fs::write(dir.path().join("a.txt"), "one").expect("write");
    let mut r = start_in(dir, &["a.txt"], Box::new(host::engine_of));
    assert!(r.session.editor().is_opening());
    r.keys("C-g");
    let told = r.session.editor().message().unwrap_or_default();
    assert!(told.starts_with("keybinds.json: "), "{told}");
}

/// 傷んだものを退けられなければ、消さずに残す。
#[test]
fn damaged_state_that_cannot_be_put_aside_is_kept() {
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("state.json"), "{ oops").expect("write");
    fs::create_dir_all(dir.path().join("state.damaged.json/in")).expect("dir");
    fs::write(dir.path().join("a.txt"), "one").expect("write");
    let mut r = start_in(dir, &["a.txt"], Box::new(host::engine_of));
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    r.keys("C-x r m");
    assert_eq!(kept(&mut r, "state.json"), "{ oops");
}
