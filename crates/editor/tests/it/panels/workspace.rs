//! ワークスペースのファイル。元: elecxzy `App.workspace*.test.tsx`、`electron/main/WorkspaceService.test.ts`

use std::path::{Path, PathBuf};

use editor::{Bottom, Effect, Store};
use serde_json::{Map, Value, json};
use testkit::{Harness, root};

const FILE: &str = "work/all.code-workspace";

/// `all.code-workspace` に並べた 2 つのフォルダと、並べていない 1 つ。
fn with_file(content: &str) -> Harness {
    let mut h = Harness::new("|test");
    for name in ["app/a.txt", "work/docs/d.txt", "other/o.txt"] {
        h.write(name, "");
    }
    h.write(FILE, content);
    h
}

const TWO: &str = "{\n  // 仕事\n  \"folders\": [\n    { \"name\": \"App\", \"path\": \"../app\" },\n    { \"path\": \"docs\" }\n  ],\n  \"settings\": {}\n}\n";

fn file() -> PathBuf {
    root().join("work").join("all.code-workspace")
}

fn lines(h: &Harness) -> Vec<String> {
    let frame = h.frame();
    let tree = frame.windows.iter().find(|w| w.is_panel).expect("tree");
    tree.rows.iter().map(|row| row.text.clone()).collect()
}

fn find(h: &mut Harness, name: &str) {
    h.keys("C-x C-f C-a C-k").type_text(&root().join(name).to_string_lossy()).keys("Enter");
}

fn opened() -> Harness {
    let mut h = with_file(TWO);
    find(&mut h, FILE);
    h
}

fn question(h: &Harness) -> Option<String> {
    match h.frame().bottom {
        Bottom::Prompt { label, .. } => Some(label),
        Bottom::Echo(_) => None,
    }
}

/// 終えた後に残っている状態。
fn state(h: &Harness) -> Map<String, Value> {
    let kept = |e: &Effect| match e {
        Effect::Remember { store: Store::State, key, value } => Some(((*key).to_owned(), value.clone())),
        _ => None,
    };
    h.effects.iter().filter_map(kept).collect()
}

fn add(h: &mut Harness, name: &str) {
    h.execute("add-folder-to-workspace", &[&root().join(name).to_string_lossy()]);
}

#[test]
fn its_folders_are_shown() {
    let h = opened();
    assert_eq!(lines(&h), ["Workspace: all", "▾ App", "    a.txt", "▾ docs", "    d.txt"]);
    assert!(h.message().starts_with("Loaded workspace: "), "{}", h.message());
    assert_eq!(state(&h)["recentFiles"][0], json!(file()));
}

/// 文字として直したいときは、読み取り専用で開くか、別のペインに開く。
#[test]
fn it_can_be_opened_as_text() {
    for command in ["find-file-read-only", "find-file-other-window"] {
        let mut h = with_file(TWO);
        h.execute(command, &[&root().join(FILE).to_string_lossy()]);
        assert_eq!(h.text(), TWO, "{command}");
        if command == "find-file-read-only" {
            h.keys("C-x C-q");
        }
        h.keys("M->").type_text("//");
        find(&mut h, "test.txt");
        find(&mut h, FILE);
        assert_eq!(h.text(), format!("{TWO}//"), "書き換えている途中なら、それを見せる");
    }
}

#[test]
fn a_broken_file_changes_nothing() {
    let mut h = opened();
    h.write("bad.code-workspace", "{");
    find(&mut h, "bad.code-workspace");
    assert!(h.message().starts_with("Cannot open "), "{}", h.message());
    h.execute("open-workspace", &[&root().join("none.code-workspace").to_string_lossy()]);
    assert!(h.message().starts_with("File not found: "), "{}", h.message());
    assert_eq!(lines(&h)[0], "Workspace: all");
}

#[test]
fn saving_changes_only_the_folders() {
    let mut h = opened();
    add(&mut h, "other");
    assert_eq!(lines(&h)[0], "Workspace: all ●");
    add(&mut h, "app");
    h.command("save-workspace");
    assert!(h.message().starts_with("Saved workspace: "), "{}", h.message());
    let text = h.disk(FILE);
    assert!(text.contains("// 仕事") && text.contains("\"settings\": {}"), "{text}");
    let paths: Vec<_> = workspace_paths(text);
    assert_eq!(paths, ["../app", "docs", "../other"], "2 度は並べない");
    assert_eq!(lines(&h)[0], "Workspace: all");
    assert_eq!(
        state(&h)["workspaceFile"],
        json!({ "path": file(), "folders": [
            { "path": "../app", "name": "App" }, { "path": "docs", "name": null }, { "path": "../other", "name": null },
        ] })
    );
}

fn workspace_paths(text: &str) -> Vec<String> {
    let mut rest = text;
    let mut paths = Vec::new();
    while let Some((_, after)) = rest.split_once("\"path\": \"") {
        let (path, after) = after.split_once('"').expect("closed");
        paths.push(path.to_owned());
        rest = after;
    }
    paths
}

#[test]
fn the_line_endings_of_the_file_stay() {
    let mut h = with_file(&TWO.replace('\n', "\r\n"));
    find(&mut h, FILE);
    add(&mut h, "other");
    h.command("save-workspace");
    let text = h.disk(FILE);
    assert_eq!(text.matches('\n').count(), text.matches("\r\n").count(), "{text:?}");
    assert!(text.contains("../other"));
}

#[test]
fn folders_are_saved_to_a_new_file() {
    let mut h = with_file(TWO);
    h.command("save-workspace");
    assert!(h.message().starts_with("No folder to save"), "{}", h.message());
    add(&mut h, "app");
    add(&mut h, "work/docs");
    h.command("save-workspace");
    assert_eq!(question(&h).as_deref(), Some("Save workspace as: "));
    let suggested = h.editor.prompt().expect("prompt").1;
    assert!(suggested.ends_with("app.code-workspace"), "{suggested}");
    h.keys("C-a C-k").type_text("mine").keys("Enter");
    assert_eq!(workspace_paths(h.disk("mine.code-workspace")), ["app", "work/docs"]);
    assert_eq!(lines(&h)[0], "Workspace: mine");
    h.command("save-workspace");
    assert_eq!(question(&h), None, "2 度目からは尋ねない");
}

/// ほかのファイルを、別のものの並びで消さない。
#[test]
fn another_file_is_not_replaced() {
    let mut h = with_file(TWO);
    add(&mut h, "other");
    h.execute("save-workspace-as", &[&root().join(FILE).to_string_lossy()]);
    assert!(h.message().ends_with("the file already exists"), "{}", h.message());
    assert_eq!(h.disk(FILE), TWO);
}

#[test]
fn unsaved_folders_are_asked_about() {
    for (answer, is_saved, is_closed) in [("y", true, true), ("n", false, true), ("C-g", false, false)] {
        let mut h = opened();
        add(&mut h, "other");
        h.command("close-workspace");
        assert_eq!(question(&h).as_deref(), Some("Save workspace all first? (y or n) "));
        h.keys(answer);
        assert_eq!(h.disk(FILE).contains("../other"), is_saved, "{answer}");
        assert_eq!(!lines(&h)[0].starts_with("Workspace"), is_closed, "{answer}");
        assert_eq!(state(&h)["workspaceFolders"] == json!([]), is_closed, "{answer}");
    }
    let mut h = opened();
    h.write("next.code-workspace", "{\"folders\": [{ \"path\": \"other\" }]}");
    add(&mut h, "other");
    find(&mut h, "next.code-workspace");
    h.keys("y");
    assert!(h.disk(FILE).contains("../other"));
    assert_eq!(lines(&h), ["Workspace: next", "▾ other", "    o.txt"], "書いてから、次を開く");
}

/// 書けなければ、手放さない。
#[test]
fn nothing_is_lost_when_saving_fails() {
    let mut h = opened();
    add(&mut h, "other");
    h.is_disk_full = true;
    h.command("close-workspace").keys("y");
    assert!(h.message().starts_with("Not saved: "), "{}", h.message());
    assert_eq!(lines(&h)[0], "Workspace: all ●");
}

#[test]
fn what_is_added_while_saving_stays_unsaved() {
    let mut h = opened();
    add(&mut h, "other");
    h.hold = true;
    h.command("save-workspace");
    h.command("save-workspace");
    assert_eq!(h.message(), "The workspace is still being saved");
    h.reply_once();
    h.hold = false;
    h.execute("add-folder-to-workspace", &[&root().to_string_lossy()]);
    h.reply();
    assert_eq!(lines(&h)[0], "Workspace: all ●");
    assert_eq!(workspace_paths(h.disk(FILE)), ["../app", "docs", "../other"]);
}

#[test]
fn it_comes_back_after_a_restart() {
    let mut h = opened();
    add(&mut h, "other");
    let kept = state(&h);
    let mut h = with_file(TWO);
    h.editor.restore(&kept);
    h.keys("C-c w");
    assert_eq!(lines(&h)[..2], ["Workspace: all ●", "▾ App"]);
    h.command("save-workspace");
    assert!(h.disk(FILE).contains("../other"));
}

/// 名前を変えたフォルダとファイルに、付いて行く。
#[test]
fn renamed_folders_are_followed() {
    let mut h = opened();
    h.keys("M-< j R C-a C-k").type_text("app2").keys("Enter");
    assert_eq!(lines(&h)[..3], ["Workspace: all ●", "▾ App", "    a.txt"]);
    h.command("save-workspace");
    assert_eq!(workspace_paths(h.disk(FILE)), ["../app2", "docs"]);
}

/// 開いただけで、ほかの PC に名乗らせない。
#[cfg(windows)]
#[test]
fn a_share_in_the_file_waits_to_be_opened() {
    let h = {
        let mut h = with_file("{\"folders\": [{ \"path\": \"//host/share\" }]}");
        find(&mut h, FILE);
        h
    };
    assert_eq!(h.shares, [""; 0]);
    assert_eq!(lines(&h).len(), 2);
    assert!(lines(&h)[1].starts_with('▸'), "{:?}", lines(&h));
}

/// どこに書いても、書いた所から数えたパスで、同じフォルダを指す。
#[test]
fn paths_are_counted_from_the_file() {
    for (file, expected) in [
        ("app/w", vec![".", "../work/docs"]),
        ("w", vec!["app", "work/docs"]),
        ("x/y/w", vec!["../../app", "../../work/docs"]),
    ] {
        let mut h = with_file(TWO);
        add(&mut h, "app");
        add(&mut h, "work/docs");
        h.execute("save-workspace-as", &[&root().join(file).to_string_lossy()]);
        let name = format!("{file}.code-workspace");
        assert_eq!(workspace_paths(h.disk(&name)), expected, "{file}");
        let mut again = with_file(TWO);
        again.write(&name, h.disk(&name));
        find(&mut again, &name);
        let folders = &state(&again)["workspaceFolders"];
        assert_eq!(folders, &json!([root().join("app"), root().join("work").join("docs")]));
        assert!(Path::new(folders[0].as_str().expect("path")).is_absolute());
    }
}

/// VS Code などで足したものを、こちらの保存で消さない。
#[test]
fn what_others_changed_in_the_file_is_kept() {
    let mut h = opened();
    add(&mut h, "other");
    h.write("new/n.txt", "");
    h.write(FILE, "{ \"folders\": [{ \"path\": \"docs\" }, { \"path\": \"../new\" }] }");
    h.command("save-workspace");
    assert_eq!(workspace_paths(h.disk(FILE)), ["docs", "../new", "../other"]);
    let roots: Vec<_> = lines(&h).into_iter().filter(|line| line.starts_with('▾')).collect();
    assert_eq!(roots, ["▾ docs", "▾ new", "▾ other"], "合わせたものを見せる");
    assert_eq!(lines(&h)[0], "Workspace: all");
}

/// 書いている間に替えると、別の並びをファイルに書く。
#[test]
fn it_is_not_switched_while_saving() {
    let mut h = opened();
    h.write("next.code-workspace", "{\"folders\": []}");
    add(&mut h, "other");
    h.hold = true;
    h.command("save-workspace");
    let next = root().join("next.code-workspace");
    for (command, args) in [("close-workspace", vec![]), ("open-workspace", vec![next.to_string_lossy()])] {
        h.execute(command, &args.iter().map(AsRef::as_ref).collect::<Vec<_>>());
        assert_eq!(h.message(), "The workspace is still being saved", "{command}");
    }
    h.hold = false;
    h.reply();
    assert_eq!(workspace_paths(h.disk(FILE)), ["../app", "docs", "../other"]);
    assert_eq!(lines(&h)[0], "Workspace: all");
}

/// 手放す前に書いているうちに足したものを、黙って捨てない。
#[test]
fn what_is_added_while_closing_stops_it() {
    let mut h = opened();
    add(&mut h, "other");
    h.hold = true;
    h.command("close-workspace").keys("y");
    h.hold = false;
    add(&mut h, "");
    h.reply();
    assert!(h.message().ends_with("try again"), "{}", h.message());
    assert_eq!(lines(&h)[0], "Workspace: all ●");
    assert_eq!(workspace_paths(h.disk(FILE)), ["../app", "docs", "../other"]);
}

#[test]
fn quitting_waits_until_it_is_saved() {
    for is_disk_full in [false, true] {
        let mut h = opened();
        add(&mut h, "other");
        h.hold = true;
        h.command("save-workspace").command("save-buffers-kill-emacs");
        assert_eq!((h.has_quit(), h.message()), (false, "Waiting for the workspace file…"));
        (h.hold, h.is_disk_full) = (false, is_disk_full);
        h.reply();
        assert_eq!(h.has_quit(), !is_disk_full, "書けなければ、終えない");
    }
}

/// ファイルが無くても、足したフォルダは使う人が並べたもの。
#[test]
fn folders_without_a_file_are_asked_about() {
    let mut h = with_file(TWO);
    add(&mut h, "other");
    h.command("close-workspace");
    assert_eq!(question(&h).as_deref(), Some("Save the added folders first? (y or n) "));
    h.keys("y");
    assert_eq!(question(&h).as_deref(), Some("Save workspace as: "));
    h.keys("C-a C-k").type_text("mine").keys("Enter");
    assert_eq!(workspace_paths(h.disk("mine.code-workspace")), ["other"]);
    assert_eq!(h.message(), "Workspace closed");
    add(&mut h, "other");
    find(&mut h, FILE);
    assert!(question(&h).is_some());
    h.keys("n");
    assert_eq!(lines(&h)[0], "Workspace: all");
}

/// 見に行っただけのフォルダは、並べても、ワークスペースには入れない。
#[test]
fn a_visited_folder_is_not_part_of_it() {
    let mut h = opened();
    let other = root().join("other");
    h.execute("dired", &[&other.to_string_lossy()]);
    assert_eq!((lines(&h)[0].as_str(), lines(&h).len()), ("Workspace: all", 7));
    h.command("save-workspace");
    assert_eq!(h.disk(FILE), TWO);
    assert_eq!(lines(&h).len(), 7, "見せたまま");
    let mut again = with_file(TWO);
    again.editor.restore(&state(&h));
    again.keys("C-c w");
    assert_eq!(lines(&again)[0], "Workspace: all");
    add(&mut h, "other");
    assert_eq!(lines(&h)[0], "Workspace: all ●");
    h.command("save-workspace");
    assert_eq!(workspace_paths(h.disk(FILE)), ["../app", "docs", "../other"]);

    let mut h = with_file(TWO);
    let outside = root().with_file_name("outside");
    h.execute("dired", &[&outside.to_string_lossy()]);
    assert_eq!(lines(&h), ["▾ outside"]);
    h.command("close-workspace");
    assert_eq!(question(&h), None, "無くして困るものは無い");
    h.execute("dired", &[&outside.to_string_lossy()]);
    h.execute("save-workspace-as", &[&root().join("mine").to_string_lossy()]);
    let written = h.disk("mine.code-workspace");
    assert_eq!(workspace_paths(written), ["../outside"], "ほかに書くものが無ければ、見えているもの");
}

/// ファイルを別のフォルダへ移すと、書いてある相対パスの指す所が変わる。
#[test]
fn a_moved_file_still_means_the_same_folders() {
    let mut h = opened();
    let to = root().join("app").join("list").join("all.code-workspace");
    h.execute("find-file-read-only", &[&file().to_string_lossy()]);
    h.execute("rename-visited-file", &[&to.to_string_lossy()]);
    assert_eq!(lines(&h)[0], "Workspace: all ●");
    h.command("save-workspace");
    let text = h.disk("app/list/all.code-workspace");
    assert_eq!(workspace_paths(text), ["..", "../../work/docs"]);
    assert!(text.contains("\"name\": \"App\"") && text.contains("\"settings\": {}"), "{text}");
}

/// いくつも一緒に開いても、尋ねている間に次のものが問いを消さない。
#[test]
fn several_files_are_opened_one_by_one() {
    for answer in ["n", "y"] {
        let mut h = opened();
        add(&mut h, "other");
        h.write("b.code-workspace", "{\"folders\": [{ \"path\": \"app\" }]}");
        h.write("c.code-workspace", "{\"folders\": [{ \"path\": \"other\" }]}");
        let paths = ["b", "c"].map(|name| root().join(format!("{name}.code-workspace")));
        let _ = h.send(editor::Input::Drop { window: None, paths: paths.to_vec() });
        assert_eq!(question(&h).as_deref(), Some("Save workspace all first? (y or n) "));
        h.keys(answer);
        assert_eq!(h.disk(FILE).contains("../other"), answer == "y");
        assert_eq!(lines(&h)[0], "Workspace: c");
        assert_eq!(state(&h)["recentFiles"][1], json!(paths[0]), "先のものも、開いている");
    }
}

/// 書いている間は、次のコマンドも打鍵も待つ。やめれば、残りは捨てる。
#[test]
fn keys_wait_while_the_next_file_waits() {
    for quits in [false, true] {
        let mut h = opened();
        add(&mut h, "other");
        h.write("b.code-workspace", "{\"folders\": [{ \"path\": \"app\" }]}");
        h.write("c.code-workspace", "{\"folders\": [{ \"path\": \"other\" }]}");
        let paths = ["b", "c"].map(|name| root().join(format!("{name}.code-workspace")));
        let _ = h.send(editor::Input::Drop { window: None, paths: paths.to_vec() });
        h.hold = true;
        h.keys("y");
        assert_eq!((question(&h), h.editor.is_waiting()), (None, true));
        if quits {
            h.editor.stop_waiting();
            assert!(!h.editor.is_waiting());
        }
        h.hold = false;
        h.reply();
        assert!(!h.editor.is_waiting());
        assert_eq!(lines(&h)[0] == "Workspace: c", !quits);
    }
}

/// 中身が空になっていても、並べていたものを外したことにしない。
#[test]
fn a_list_that_is_gone_is_written_again() {
    for (left, rest) in [("", ""), ("{ \"settings\": {} }", "\"settings\": {}")] {
        let mut h = opened();
        h.write(FILE, left);
        h.command("save-workspace");
        let text = h.disk(FILE);
        assert_eq!(workspace_paths(text), ["../app", "docs"], "{left}: {}", h.message());
        assert!(text.contains(rest));
        assert_eq!(lines(&h)[0], "Workspace: all");
    }
}

/// 起動のときに渡したものは、渡した順に開く。
#[test]
fn files_given_together_are_opened_in_order() {
    let (first, next, text) = (FILE, "next.code-workspace", "app/a.txt");
    for names in [[text, first, next], [first, text, next], [first, next, text], [first, next, next]] {
        let mut h = with_file(TWO);
        h.write(next, "{\"folders\": [{ \"path\": \"other\" }]}");
        for name in names {
            h.editor.open(root().join(name));
        }
        h.keys("C-l");
        assert_eq!(lines(&h)[0], "Workspace: next", "{names:?}");
    }
}

/// 同じフォルダを 2 度書いてあっても、1 つだけ見せる。
#[test]
fn a_folder_written_twice_is_shown_once() {
    let once = r#"{"folders": [{"path": "../app"}, {"path": "docs"}]}"#;
    let twice =
        r#"{"folders": [{"path": "../app"}, {"path": "docs"}, {"path": "./docs"}, {"path": "../app"}]}"#;
    let shown = [once, twice].map(|content| {
        let mut h = with_file(content);
        find(&mut h, FILE);
        lines(&h)
    });
    assert!(shown[0].iter().any(|line| line.contains("docs")), "{shown:?}");
    assert_eq!(shown[0], shown[1]);
}
