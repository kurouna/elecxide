//! ネットワークの上には、使う人が選ぶまで触らない。Windows は触るだけで、相手に認証情報を送る。

use editor::{Bottom, HostEvent, Input};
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

#[test]
fn an_added_folder_of_the_last_run_waits_to_be_opened() {
    let mut h = restored(&json!({ "workspaceFolders": [SHARE] }));
    h.keys("C-c w");
    look_around(&mut h);
    assert_eq!(h.shares, [""; 0]);
    h.keys("M-< Space");
    assert!(h.shares.iter().any(|s| s.contains("ListDir")), "{:?}", h.shares);
}

/// 今のファイルがネットワークの上にあれば、打ったものがそう見えなくても、行き先はそこになる。
#[test]
fn folders_are_refused_wherever_they_are_typed_from() {
    for (command, name) in [("dired", SHARE), ("dired", "sub"), ("add-folder-to-workspace", "..")] {
        let mut h = Harness::new("|test");
        h.open(&format!("{SHARE}/a.txt"), "|x");
        h.shares.clear();
        h.command(command).keys("C-a C-k").type_text(name).keys("Enter");
        let Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("{command} {name}") };
        assert_eq!(notice.as_deref(), Some("Network folders are not listed"), "{name}");
        assert_eq!(h.shares, [""; 0], "{name}");
    }
}
