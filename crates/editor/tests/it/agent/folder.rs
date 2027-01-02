//! どのフォルダで働くか。

use agent::{Event, Order as Wish};
use editor::Bottom;
use settings::Settings;
use testkit::{Harness, root};

use super::{TOGGLE, end, hear, message, panes, started, talk, told, trusting};

const NEW: &str = "agent-new-conversation";

/// `app` と `lib` をワークスペースに足し、保管庫の中の `a.rs` を見ている所。
pub fn workspace(folders: &[&str]) -> Harness {
    let mut h = Harness::with_settings(Settings::default());
    h.open("a.rs", "one|\n");
    for name in folders {
        h.execute("add-folder-to-workspace", &[&root().join(name).to_string_lossy()]);
    }
    h
}

fn label(h: &Harness) -> String {
    h.editor.prompt().map(|(label, _)| label.to_owned()).unwrap_or_default()
}

/// フォルダを選ぶ問いを開く。
fn choose(h: &mut Harness) -> &mut Harness {
    h.keys("C-u M-x").type_text(NEW).keys("Enter")
}

fn asked_folder(h: &Harness) -> String {
    let Bottom::Prompt { popup, .. } = h.frame().bottom else { panic!("no question") };
    popup.items[0].trim_start_matches("Folder:").trim().to_owned()
}

fn last_dir(h: &Harness) -> std::path::PathBuf {
    started(h).last().expect("an agent").2.clone()
}

/// 見えるだけで、話したうちには入らない。
#[test]
fn the_folder_is_shown_at_the_top() {
    let mut h = trusting();
    h.command(TOGGLE);
    assert_eq!(talk(&h), format!("Works in {}\n\nStarting…", root().display()));
    hear(&mut h, vec![Event::Ready]);
    end(&mut h, Ok(()));
    h.type_text("go").keys("Enter");
    hear(&mut h, vec![Event::Ready]);
    assert!(!talk(&h).contains("does not remember"), "{}", talk(&h));
}

/// 家の中なら `~` に縮める。パスに、使う人の名前が入っている。
#[test]
fn the_home_folder_is_not_written_out() {
    let mut h = Harness::with_environment(Settings::default(), |env| env.home = root());
    h.inner_tree = Some(root().join("inner"));
    h.open("inner/a.rs", "|");
    h.command(TOGGLE);
    let short = std::path::Path::new("~").join("inner").display().to_string();
    assert_eq!(asked_folder(&h), short);
    h.keys("y");
    assert!(talk(&h).starts_with(&format!("Works in {short}\n")), "{}", talk(&h));
}

/// 選んだ先の信頼を尋ねて、そこで起こす。
#[test]
fn another_folder_can_be_chosen() {
    let mut h = workspace(&["app", "lib"]);
    choose(&mut h);
    assert_eq!(label(&h), "Work in folder: ");
    h.type_text("lib").keys("Enter");
    assert!(label(&h).starts_with("Let Claude read"), "{}", label(&h));
    assert_eq!(asked_folder(&h), root().join("lib").display().to_string());
    h.keys("n");
    assert!(started(&h).is_empty());
    choose(&mut h).type_text("lib").keys("Enter y");
    assert_eq!(last_dir(&h), root().join("lib"));
    // 始まる前にやめて送っても、選んだフォルダのまま
    h.command("agent-stop").type_text("go").keys("Enter");
    assert_eq!((started(&h).len(), last_dir(&h)), (2, root().join("lib")));
    // 働いている間に選べば、残して、別に始める
    hear(&mut h, vec![Event::Ready]);
    choose(&mut h).type_text("app").keys("Enter y");
    assert_eq!((started(&h).len(), last_dir(&h)), (3, root().join("app")));
    assert!(h.message().contains("keeps working"), "{}", h.message());
}

/// 使うはずのフォルダがネットワークの上でも、ほかを選べる。
#[cfg(windows)]
#[test]
fn a_network_folder_does_not_stop_the_choice() {
    let mut h = workspace(&[]);
    h.write("w.code-workspace", r#"{"folders": [{"path": "//server/share"}, {"path": "lib"}]}"#);
    h.execute("open-workspace", &[&root().join("w.code-workspace").to_string_lossy()]);
    h.keys("C-x o");
    h.command(NEW);
    assert!(h.message().contains("network") && h.message().contains("C-u"), "{}", h.message());
    // 働けない所に留めてしまわない
    h.command("agent-add-context");
    assert!(h.message().contains("network"), "{}", h.message());
    choose(&mut h).type_text("server").keys("Enter");
    assert_eq!(label(&h), "Work in folder: ", "並ばない");
    h.keys("C-a C-k").type_text("lib").keys("Enter y");
    assert_eq!(last_dir(&h), root().join("lib"));
}

/// 尋ねている間にワークスペースが替わっても、尋ねたフォルダで起こす。
#[test]
fn the_folder_does_not_change_while_it_is_asked_about() {
    for is_chosen in [false, true] {
        let mut h = workspace(&["app"]);
        h.open("app/new/a.rs", "|");
        let inner = root().join("app").join("new").to_string_lossy().into_owned();
        if is_chosen {
            choose(&mut h).type_text("app").keys("Enter");
        } else {
            h.command(NEW);
        }
        h.execute("add-folder-to-workspace", &[&inner]);
        h.keys("y");
        assert_eq!(last_dir(&h), root().join("app"), "{is_chosen}");
    }
}

/// 保管庫を調べ終わる前に決めると、中の 1 つのフォルダで働かせてしまう。
#[test]
fn a_folder_still_being_looked_at_is_not_kept() {
    let looking = || {
        let mut h = Harness::default();
        h.write("src/a.rs", "x");
        h.hold = true;
        h.execute("find-file", &["src/a.rs"]);
        h.reply_once();
        h
    };
    let mut h = looking();
    h.command("agent-add-context");
    assert_eq!((h.message(), started(&h).len()), ("Still looking at this folder: try again", 0));
    h.reply();
    h.command("agent-add-context");
    assert_eq!(message(&h), "src/a.rs\n");
    h.keys("Enter y");
    assert_eq!(last_dir(&h), root());
    let mut h = looking();
    choose(&mut h).type_text("src").keys("Enter");
    assert_eq!(label(&h), "Work in folder: ", "まだ並ばない");
}

/// 始め直してフォルダが替わっても、足した名前は同じファイルを指す。
#[test]
fn names_follow_the_folder() {
    let outside = root().join("app").join("a.rs").to_string_lossy().replace('\\', "/");
    for is_running in [false, true] {
        let mut h = workspace(&["app", "lib"]);
        h.open("app/a.rs", "|");
        if is_running {
            h.command(TOGGLE).keys("y");
        }
        h.command("agent-add-context").type_text("see a.rs, data.rs, x/a.rs");
        h.keys("C-x o");
        h.open("lib/b.rs", "|");
        h.command(NEW).keys("y");
        assert_eq!(last_dir(&h), root().join("lib"), "{is_running}");
        let text = message(&h);
        assert_eq!(text, format!("{outside}\nsee {outside}, data.rs, x/a.rs"), "{is_running}");
        // 戻れば、また短くなる
        h.keys("C-x o");
        h.open("app/a.rs", "|");
        h.command(NEW);
        if h.editor.prompt().is_some() {
            h.keys("y");
        }
        assert_eq!(message(&h), "a.rs\nsee a.rs, data.rs, x/a.rs", "{is_running}");
    }
}

/// 名前の一部が同じでも、関わりの無いファイルは保存を尋ねない。
#[test]
fn only_the_whole_name_counts() {
    let mut h = workspace(&["app", "lib"]);
    h.open("app/a.rs", "|");
    h.type_text("!").command("agent-add-context").keys("C-x h Delete C-x o");
    h.open("lib/b.rs", "|");
    h.command(NEW).keys("y");
    hear(&mut h, vec![Event::Ready]);
    h.type_text("data.rs").keys("Enter");
    assert_eq!(told(&h), [Wish::Say("data.rs".into())], "{}", label(&h));
}

/// 消しても、戻せば、その名前の通じるフォルダで始める。
#[test]
fn bringing_back_the_message_brings_back_its_folder() {
    let mut h = workspace(&["app", "lib"]);
    h.open("app/a.rs", "|");
    h.command("agent-add-context").keys("C-x h Delete");
    assert_eq!(message(&h), "");
    h.keys("C-/");
    assert_eq!(message(&h), "a.rs\n");
    h.keys("C-x o");
    h.open("lib/b.rs", "|");
    h.command(TOGGLE);
    h.keys("y");
    assert_eq!(last_dir(&h), root().join("app"));
}

/// 始めた後に、見ているファイルを替えても変わらない。
#[test]
fn it_stays_where_it_was_started() {
    let mut h = trusting();
    h.command(TOGGLE).command("agent-stop").keys("C-x o");
    h.inner_tree = Some(root().join("inner"));
    h.open("inner/b.rs", "|");
    h.command("agent-add-context").keys("Enter");
    assert_eq!((started(&h).len(), last_dir(&h)), (2, root()));
    hear(&mut h, vec![Event::Ready]);
    assert_eq!(told(&h), [Wish::Say("inner/b.rs\n".into())]);
}

/// 始める前に名前を足したら、その名前の通じるフォルダで始める。消せば、また見ているものに従う。
#[test]
fn a_name_in_the_message_keeps_the_folder() {
    for is_erased in [false, true] {
        let mut h = trusting();
        h.command("agent-add-context");
        assert_eq!((message(&h).as_str(), started(&h).len()), ("a.rs\n", 0));
        if is_erased {
            h.keys("C-x h Delete");
        }
        h.keys("C-x o");
        h.inner_tree = Some(root().join("inner"));
        h.open("inner/b.rs", "|");
        h.command("agent-add-context").keys("Enter");
        if is_erased {
            h.keys("y");
        }
        let expected = if is_erased { root().join("inner") } else { root() };
        assert_eq!(last_dir(&h), expected, "{is_erased}");
    }
}

/// 名前を書いたファイルは、フォルダの外にあっても、送る前に保存するか尋ねる。
#[test]
fn a_named_file_outside_is_saved_too() {
    let mut h = Harness::default();
    h.inner_tree = Some(root().join("inner"));
    h.open("inner/a.rs", "|");
    h.command(TOGGLE).keys("y");
    hear(&mut h, vec![Event::Ready]);
    h.keys("C-x o");
    h.open("out.rs", "x|");
    h.type_text("!");
    let wants = |h: &Harness| label(h).starts_with("Save out.rs first");
    h.command("agent-add-context").keys("Enter");
    assert!(wants(&h), "{}", label(&h));
    h.keys("n");
    // 送ったものを戻して、もう 1 度送るときも
    h.keys("M-p Enter");
    assert!(wants(&h), "{}", label(&h));
    h.keys("C-g C-x h Delete").type_text("other").keys("Enter");
    assert_eq!(label(&h), "", "名前を消せば、関わりが無い");
    assert_eq!(panes(&h).len(), 2);
}

/// ワークスペースのフォルダが先。無ければ、見ているファイルの保管庫。
#[test]
fn the_workspace_decides_where_to_work() {
    type Case = (&'static [&'static str], &'static str, &'static str);
    let cases: &[Case] = &[
        (&["app", "lib"], "lib/src/a.rs", "lib"),
        (&["app", "lib"], "app/a.rs", "app"),
        (&["app", "app/inner"], "app/inner/x/a.rs", "app/inner"),
        (&["app/inner", "app"], "app/inner/x/a.rs", "app/inner"),
        (&["app", "app/inner"], "app/a.rs", "app"),
        (&["app", "lib"], "application/a.rs", "app"),
        (&["lib", "app"], "out/a.rs", "lib"),
        (&[], "out/a.rs", ""),
    ];
    for (folders, file, expected) in cases {
        let mut h = workspace(folders);
        h.open(file, "|");
        h.command(NEW).keys("y");
        let expected = if expected.is_empty() { root() } else { editor::join(&root(), expected.as_ref()) };
        assert_eq!(last_dir(&h), expected, "{folders:?} {file}");
    }
    // ファイルでないものを見ている
    let mut h = workspace(&["app", "lib"]);
    h.command("scratch-buffer").command(NEW).keys("y");
    assert_eq!(last_dir(&h), root().join("app"));
    // ファイルでなくても、フォルダを持つもの
    let mut h = workspace(&["app", "lib"]);
    h.open("lib/a.md", "# x|");
    h.command("preview-markdown").command("delete-other-windows").command(NEW).keys("y");
    assert_eq!(last_dir(&h), root().join("lib"));
}

/// 大文字と小文字の違いで、使う人の名前が出てしまわない。
#[test]
fn the_home_folder_is_short_in_any_case() {
    let mut h = Harness::with_environment(Settings::default(), |env| {
        env.home = root().join("Home");
        env.ignore_path_case = true;
    });
    h.execute("add-folder-to-workspace", &[&root().join("home").join("app").to_string_lossy()]);
    h.command(NEW);
    assert_eq!(asked_folder(&h), std::path::Path::new("~").join("app").display().to_string());
}

#[test]
fn case_does_not_matter_where_the_system_ignores_it() {
    for (ignores, expected) in [(true, "lib"), (false, "app")] {
        let mut h = Harness::with_environment(Settings::default(), |env| env.ignore_path_case = ignores);
        for name in ["app", "lib"] {
            h.execute("add-folder-to-workspace", &[&root().join(name).to_string_lossy()]);
        }
        h.open("LIB/a.rs", "|");
        h.command(NEW).keys("y");
        assert_eq!(last_dir(&h), root().join(expected), "{ignores}");
    }
}

/// 見に行っただけのフォルダは、ワークスペースに入らない。
#[test]
fn a_visited_folder_is_not_worked_in() {
    let mut h = workspace(&[]);
    h.execute("dired", &[&root().join("other").to_string_lossy()]);
    h.command(NEW).keys("y");
    assert_eq!(last_dir(&h), root());
}

/// ワークスペースで決まるなら、保管庫を調べ終わるのを待たない。尋ねた後に替えても、尋ねたフォルダで起こす。
#[test]
fn the_folder_asked_about_is_the_one_used() {
    let mut h = workspace(&["app"]);
    h.hold = true;
    h.write("app/new/a.rs", "x");
    h.execute("find-file", &["app/new/a.rs"]);
    h.reply_once();
    h.command(NEW);
    assert_eq!(asked_folder(&h), root().join("app").display().to_string());
    h.reply();
    h.keys("y");
    assert_eq!(last_dir(&h), root().join("app"));
    // 始めた後にワークスペースを替えても、動いている会話はそのまま
    h.execute("add-folder-to-workspace", &[&root().join("app").join("new").to_string_lossy()]);
    hear(&mut h, vec![Event::Ready]);
    h.command("agent-add-context");
    assert_eq!(message(&h), "new/a.rs\n");
    h.keys("C-x h Delete").command(NEW);
    assert_eq!(asked_folder(&h), root().join("app").join("new").display().to_string());
}
