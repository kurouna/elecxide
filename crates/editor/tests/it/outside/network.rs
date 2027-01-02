//! ネットワークの上には、使う人が選ぶまで触らない。Windows は触るだけで、相手に認証情報を送る。

use editor::is_network;
use editor::{HostEvent, Input};
use serde_json::{Value, json};
use testkit::Harness;

const SHARE: &str = "//host/share/dir";

fn restored(state: &Value) -> Harness {
    let mut h = Harness::new("|test");
    let state = state.as_object().expect("object");
    h.editor.restore(state);
    h.editor.restore_session(state);
    h.settle();
    h
}

/// 起動した後に、ひとりでに起こること。
fn look_around(h: &mut Harness) {
    for event in [HostEvent::Activated(true), HostEvent::Touched, HostEvent::Activated(false)] {
        let _ = h.send(Input::Host(event));
    }
    h.elapse();
}

#[test]
fn a_file_of_the_last_run_waits_to_be_chosen() {
    let file = format!("{SHARE}/a.txt");
    let window = json!({ "weight": 1., "file": file });
    let split = json!({ "weight": 1., "row": [window, window] });
    for layout in [window, split] {
        let mut h = restored(&json!({ "session": { "files": [file], "layout": layout, "focus": 0 } }));
        look_around(&mut h);
        assert_eq!(h.shares, [""; 0]);
        assert!(!h.editor.is_opening(), "打った文字を待たせない");
        h.hold = true;
        h.keys("C-x b").type_text("a.txt").keys("Enter");
        assert!(h.shares.iter().any(|s| s.contains("Load")), "選べば読む: {:?}", h.shares);
    }
}

/// レジスタは、使うまで触らない。使えば、選んだことになる。Windows のほかでは、`//host` はこの PC の `/host` のこと。
#[cfg(windows)]
#[test]
fn a_register_of_the_last_run_waits_to_be_used() {
    let place = json!({ "path": format!("{SHARE}/a.txt"), "line": 0, "column": 0 });
    for (register, ask) in [(place.clone(), "Open"), (json!({ "layout": place, "focus": 0 }), "Load")] {
        let mut h = restored(&json!({ "registers": { "r": register } }));
        h.keys("C-c r");
        look_around(&mut h);
        assert_eq!(h.shares, [""; 0]);
        h.hold = true;
        h.keys("C-x r j r");
        assert!(h.shares.iter().any(|s| s.contains(ask)), "{:?}", h.shares);
    }
}

#[test]
fn an_added_folder_of_the_last_run_waits_to_be_opened() {
    let mut h = restored(&json!({ "workspaceFolders": [SHARE] }));
    h.keys("C-c w");
    look_around(&mut h);
    assert_eq!(h.shares, [""; 0]);
    h.keys("M-< Space");
    assert!(h.shares.iter().any(|s| s.contains("ListDir")), "{:?}", h.shares);
}

/// ワークスペースのファイルに書いてあるフォルダ。上と下を並べても、下へ行くために上を開かない。
#[cfg(windows)]
#[test]
fn folders_named_in_a_file_wait_to_be_opened() {
    let mut h = Harness::new("|test");
    h.write(
        "w.code-workspace",
        r#"{"folders": [{"path": "//host/share/dir/sub"}, {"path": "//host/share/dir"}]}"#,
    );
    // 今のファイルまで開き終えてから
    h.keys("C-c w q");
    h.execute("open-workspace", &[&testkit::root().join("w.code-workspace").to_string_lossy()]);
    look_around(&mut h);
    assert_eq!(h.shares, [""; 0]);
}

/// この PC にあるように見えても、リンクの先がネットワークの上なら、使う人が開くまで調べない。
#[test]
fn a_link_to_a_share_waits_to_be_opened() {
    let mut h = Harness::new("|test");
    h.write("link/a.txt", "");
    h.write("w.code-workspace", r#"{"folders": [{"path": "link"}]}"#);
    h.far = vec![testkit::root().join("link")];
    h.execute("open-workspace", &[&testkit::root().join("w.code-workspace").to_string_lossy()]);
    look_around(&mut h);
    let rows = |h: &Harness| {
        let frame = h.frame();
        let tree = frame.windows.iter().find(|w| w.is_panel).expect("tree");
        tree.rows.iter().map(|row| row.text.clone()).collect::<Vec<_>>()
    };
    assert_eq!(rows(&h), ["Workspace: w", "▸ link"]);
    h.keys("M-< j Space");
    assert_eq!(rows(&h), ["Workspace: w", "▾ link", "    a.txt"]);

    // ひとりでに調べ直すときは触らず、頼めば調べ直す
    h.write("link/b.txt", "");
    look_around(&mut h);
    assert_eq!(rows(&h), ["Workspace: w", "▾ link", "    a.txt"]);
    h.command("tree-reload");
    assert_eq!(rows(&h), ["Workspace: w", "▾ link", "    a.txt", "    b.txt"]);

    // 使う人が名前で選んだもの
    for command in ["dired", "add-folder-to-workspace"] {
        let mut h = Harness::new("|test");
        let link = testkit::root().with_file_name("link");
        h.files.insert(link.join("a.txt"), h.files[&testkit::root().join("test.txt")].clone());
        h.far = vec![link.clone()];
        h.execute(command, &[&link.to_string_lossy()]);
        assert_eq!(rows(&h), ["▾ link", "    a.txt"], "{command}");
    }

    // 調べている間に選んだものは、選んだものとして調べ直す
    let mut h = Harness::new("|test");
    h.write("link/a.txt", "");
    h.write("w.code-workspace", r#"{"folders": [{"path": "link"}]}"#);
    h.far = vec![testkit::root().join("link")];
    h.hold = true;
    h.execute("open-workspace", &[&testkit::root().join("w.code-workspace").to_string_lossy()]);
    h.reply_once();
    let asks = |h: &Harness| {
        let is_link = |e: &&editor::Effect| matches!(e, editor::Effect::Start(_, editor::Task::ListDir { dir, .. }) if dir.ends_with("link"));
        h.held.iter().filter(is_link).count()
    };
    assert_eq!(asks(&h), 1, "{:?}", h.held);
    h.execute("dired", &[&testkit::root().join("link").to_string_lossy()]);
    h.reply();
    look_around(&mut h);
    assert_eq!(rows(&h), ["Workspace: w", "▾ link", "    a.txt"]);

    // 断られても、よそにある今のファイルまでは開く
    let mut h = Harness::new("|test");
    h.write("link/a.txt", "");
    h.open("proj/src/lib/one.rs", "|x");
    h.write("w.code-workspace", r#"{"folders": [{"path": "link"}, {"path": "proj"}]}"#);
    h.far = vec![testkit::root().join("link")];
    h.execute("open-workspace", &[&testkit::root().join("w.code-workspace").to_string_lossy()]);
    look_around(&mut h);
    assert!(rows(&h).iter().any(|row| row.trim() == "one.rs"), "{:?}", rows(&h));

    // 大文字と小文字を打ち違えても、選んだもの
    #[cfg(windows)]
    {
        let mut h = Harness::new("|test");
        h.write("link/a.txt", "");
        h.far = vec![testkit::root().join("link")];
        h.keys("C-c w q");
        h.execute("add-folder-to-workspace", &[&testkit::root().to_string_lossy()]);
        h.execute("dired", &[&testkit::root().join("LINK").to_string_lossy()]);
        assert!(rows(&h).iter().any(|row| row.trim() == "a.txt"), "{:?}", rows(&h));

        let mut h = Harness::new("|test");
        h.write("link/a.txt", "");
        h.write("w.code-workspace", r#"{"folders": [{"path": "link"}]}"#);
        h.far = vec![testkit::root().join("link")];
        h.execute("open-workspace", &[&testkit::root().join("w.code-workspace").to_string_lossy()]);
        assert_eq!(rows(&h), ["Workspace: w", "▸ link"]);
        h.execute("add-folder-to-workspace", &[&testkit::root().join("LINK").to_string_lossy()]);
        assert_eq!(rows(&h)[1..], ["▾ link", "    a.txt"]);
    }

    // 行く先の途中にあるので開けたもの
    for path in ["link", "."] {
        let mut h = Harness::new("|test");
        h.write("link/sub/a.txt", "");
        h.write(
            "w.code-workspace",
            &format!(r#"{{"folders": [{{"path": "link/sub"}}, {{"path": "{path}"}}]}}"#),
        );
        h.far = vec![testkit::root().join("link")];
        h.keys("C-c w q");
        h.execute("open-workspace", &[&testkit::root().join("w.code-workspace").to_string_lossy()]);
        look_around(&mut h);
        assert_eq!(rows(&h)[1], "▸ sub");
        assert!(rows(&h).iter().any(|row| row.trim() == "▸ link"), "{:?}", rows(&h));
    }
}

/// 今のファイルがネットワークの上にあれば、打ったものがそう見えなくても、行き先はそこになる。Windows のほかでは、`//host` はこの PC の `/host` のこと。
#[cfg(windows)]
#[test]
fn folders_are_refused_wherever_they_are_typed_from() {
    for (command, name) in [("dired", SHARE), ("dired", "sub"), ("add-folder-to-workspace", "..")] {
        let mut h = Harness::new("|test");
        h.open(&format!("{SHARE}/a.txt"), "|x");
        h.shares.clear();
        h.command(command).keys("C-a C-k").type_text(name).keys("Enter");
        let editor::Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("{command} {name}") };
        assert_eq!(notice.as_deref(), Some("Network folders are not listed"), "{name}");
        assert_eq!(h.shares, [""; 0], "{name}");
    }
}

/// 触るだけで相手に認証情報を送る場所を、書き方だけで見分ける。
#[test]
fn shares_are_told_from_drives() {
    for far in [
        r"\\host\share",
        "//host/share",
        r"\/host\share",
        r"\\",
        r"\\?\UNC\host\share",
        r"\\?\unc\host\share",
        r"\\.\UNC\host\share",
        r"\\.\C:\a",
        r"\\?\GLOBALROOT\Device\Mup\host\share",
        r"\\?\C:",
        r"\\?\1:\a",
        r"\\?\Volumes\a",
        r"\\.\Volume{0-0}\a",
        r"\\?\",
        "//?/UNC/host/share",
    ] {
        assert!(is_network(far), "{far}");
    }
    for near in [r"\\?\Volume{0-0}\a", r"\\?\C:\", r"\\?\c:\a\b.txt", r"C:\a", "C:/a", "/a", r"\a", "a", ""] {
        assert!(!is_network(near), "{near}");
    }
}

/// `//host/share` と `\\HOST\Share` は、同じ所。
#[cfg(windows)]
#[test]
fn a_share_is_the_same_however_it_is_written() {
    let mut h = Harness::new("|test");
    h.execute("find-file", &["//host/share/a.txt"]).type_text("mine");
    for (path, text) in [(r"\\HOST\Share\A.txt", "mine"), (r"\\host\other\a.txt", "")] {
        h.execute("find-file", &[path]);
        assert_eq!(h.text(), text, "{path}");
    }
}
