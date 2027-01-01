use super::{App, is_skipped, start, start_in};

#[test]
fn what_is_typed_reaches_the_disk() {
    if is_skipped() {
        return;
    }
    let mut app = start("typing", "", "");
    app.type_text("Hello, World!").keys("Enter Tab a C-a C-k");
    assert_eq!(app.saved(), format!("Hello, World!{}", platform::LINE_ENDING));
    app.keys("C-/ C-x C-s");
    app.until("undo", |app| app.read("a.txt").ends_with('a'));
    app.keys("C-x C-c");
    app.ends();
}

/// 閉じるボタンは、問いに答えるまで待つ。
#[test]
fn closing_asks_about_what_is_not_saved() {
    if is_skipped() {
        return;
    }
    let mut app = start("closing", "", "a");
    app.type_text("b");
    app.actor.close().expect("close");
    app.keys("C-g").type_text("c");
    assert_eq!(app.saved(), "bca", "取りやめれば、続きを打てる");
    app.type_text("d");
    app.actor.close().expect("close");
    app.keys("y");
    assert_eq!(app.ends().path().join("a.txt").metadata().expect("a.txt").len(), 4);
}

/// 閉じても裏で動き続ける。この画面には通知領域が無いので、隠す代わりに最小化する。
#[test]
fn closing_can_leave_it_running() {
    if is_skipped() {
        return;
    }
    let mut app = start("background", r#", "closeToTray": true"#, "a");
    app.type_text("b");
    app.actor.close().expect("close");
    app.until("最小化", |app| app.actor.is_minimized());
    app.type_text("c");
    assert_eq!(app.saved(), "bca");
    app.run("save-buffers-kill-emacs");
    app.ends();
}

#[test]
fn settings_and_keys_are_read_and_kept() {
    if is_skipped() {
        return;
    }
    let mut app = start("settings", "", "a\nb");
    let keys = r#"{ "C-c z": "end-of-buffer" }"#;
    std::fs::write(app.dir.path().join("config/keybinds.json"), keys).expect("keys");
    app.run("toggle-line-wrapping").keys("C-x C-c");
    let dir = app.ends();
    let kept = std::fs::read_to_string(dir.path().join("config/config.json")).expect("config");
    assert!(kept.contains("\"lineWrapping\"") && kept.contains("\"clipboardIntegration\""), "{kept}");

    // 名指しせずに起こせば、開いていたものを覚え、次はそこから始まる
    let mut app = start_in("session", dir, &[]);
    let file = app.dir.path().join("a.txt").display().to_string();
    app.keys("C-x C-f C-a C-k").type_text(&file).keys("Enter");
    app.until("開く", |app| app.actor.title().starts_with("a.txt - "));
    app.keys("C-x C-c");
    let dir = app.ends();
    let mut app = start_in("session-again", dir, &[]);
    app.until("前の続き", |app| app.actor.title().starts_with("a.txt - "));
    app.keys("C-c z x");
    assert_eq!(app.saved(), "a\nbx");
}

/// 保存していないものがある間は、シャットダウンで黙って終わらされない。
#[test]
fn shutting_down_waits_for_what_is_not_saved() {
    if is_skipped() {
        return;
    }
    let mut app = start("shutdown", "", "a");
    assert!(app.actor.may_shut_down().expect("an answer"));
    app.type_text("b");
    app.until("待たせる", |app| !app.actor.may_shut_down().expect("an answer"));
    assert_eq!(app.saved(), "ba");
    app.until("終えてよい", |app| app.actor.may_shut_down().expect("an answer"));
}

/// 次に起こしたときも、同じ大きさで出る。
#[test]
fn the_size_of_the_window_is_kept() {
    if is_skipped() {
        return;
    }
    const SIZE: (i32, i32) = (731, 517);
    let mut app = start("size", "", "a");
    app.actor.resize(SIZE.0, SIZE.1).expect("resize");
    let is_close = |app: &App| {
        let (width, height) = app.actor.size().expect("size");
        // 画面の倍率で、1 画素ほど丸められる
        width.abs_diff(SIZE.0) <= 2 && height.abs_diff(SIZE.1) <= 2
    };
    app.until("大きさ", |app| is_close(app));
    app.keys("C-x C-c");
    let dir = app.ends();
    let mut app = start_in("size-again", dir, &["a.txt"]);
    app.until("元の大きさ", |app| is_close(app));
}
