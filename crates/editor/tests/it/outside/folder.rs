//! 元: elecxzy `keybinds/DirectoryCommands.test.ts`

use editor::{Effect, Store, Task};
use serde_json::json;
use settings::Settings;
use testkit::{Harness, root};

fn stored(h: &Harness) -> Vec<String> {
    let kept = |e: &Effect| match e {
        Effect::Remember { store: Store::Settings, key: "currentDirectory", value } => {
            Some(value.as_str().expect("path").to_owned())
        }
        _ => None,
    };
    h.effects.iter().filter_map(kept).collect()
}

fn told(h: &mut Harness) -> String {
    h.command("get-current-directory").message().to_owned()
}

/// ファイルの無いバッファから、`C-x C-f` で始まるフォルダ。
fn starts_at(h: &mut Harness) -> String {
    let (_, input) = h.keys("C-x C-f").editor.prompt().expect("prompt");
    h.keys("C-g");
    input
}

#[test]
fn the_chosen_folder_is_the_base_of_files_without_one() {
    let mut h = Harness::default();
    h.write("sub/a.txt", "");
    assert_eq!(told(&mut h), format!("Current directory: {}", root().display()));
    h.command("set-current-directory").type_text("sub").keys("Enter");
    let sub = root().join("sub");
    assert_eq!(h.message(), format!("Current directory: {}", sub.display()));
    assert_eq!(told(&mut h), h.message());
    assert_eq!(stored(&h), [sub.to_string_lossy()]);
    assert!(starts_at(&mut h).trim_end_matches(['/', '\\']).ends_with("sub"));
    h.keys("C-c w");
    assert!(h.text().contains("a.txt"), "ツリーも、そこを見せる: {}", h.text());

    h.open("test.txt", "|");
    assert!(!starts_at(&mut h).trim_end_matches(['/', '\\']).ends_with("sub"), "自分のフォルダが先");

    h.execute("set-current-directory", &["default"]);
    assert_eq!(h.message(), format!("Current directory: {}", root().display()));
    assert_eq!(stored(&h).last().map(String::as_str), Some(""));
}

#[test]
fn a_folder_that_is_not_there_is_refused() {
    let mut h = Harness::default();
    h.write("a.txt", "");
    for (typed, told) in [("none", "No such directory: "), ("a.txt", " is not a directory")] {
        h.command("set-current-directory").type_text(typed).keys("Enter");
        assert!(h.message().contains(told), "{}", h.message());
    }
    assert!(stored(&h).is_empty());
}

/// Windows のほかでは、`//host` はこの PC の `/host` のこと。
#[cfg(windows)]
#[test]
fn a_network_folder_is_refused() {
    let mut h = Harness::default();
    h.command("set-current-directory").keys("C-a C-k").type_text("//host/share").keys("Enter");
    let editor::Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("prompt") };
    assert_eq!(notice.as_deref(), Some("A network folder cannot be the current one"));
    assert!(stored(&h).is_empty() && h.shares.is_empty());
}

/// 後から選んだ方が勝つ。
#[test]
fn only_the_last_choice_counts() {
    let mut h = Harness::default();
    h.write("a/x", "");
    h.write("b/x", "");
    h.hold = true;
    h.execute("set-current-directory", &["a"]).execute("set-current-directory", &["default"]);
    h.hold = false;
    h.reply();
    assert!(!h.message().ends_with('a'), "{}", h.message());
    h.hold = true;
    h.execute("set-current-directory", &["a"]).execute("set-current-directory", &["b"]);
    let asked = |e: &Effect| matches!(e, Effect::Start(_, Task::Stat(_)));
    assert_eq!(h.held.iter().filter(|e| asked(e)).count(), 2);
    h.reply();
    assert_eq!(stored(&h), ["", &root().join("b").to_string_lossy()]);
}

/// 設定に書いてあっても、読めないものと、触るだけで名乗るものは使わない。
#[test]
fn an_unusable_setting_is_ignored() {
    for written in ["sub", "//host/share"] {
        let mut settings = Settings::default();
        settings.read(&json!({ "currentDirectory": written }).to_string());
        let mut h = Harness::with_settings(settings);
        assert_eq!(told(&mut h), format!("Current directory: {}", root().display()), "{written}");
        assert_eq!(h.shares, [""; 0]);
    }
}
