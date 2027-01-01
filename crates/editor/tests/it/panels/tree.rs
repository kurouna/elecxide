//! ファイルツリー。元: elecxzy `hooks/useWorkspaceSidebar*.test.ts`、`components/WorkspaceSidebar*.dom.test.tsx`

use editor::{
    Bottom, DirEntry, Effect, FileKind, HostEvent, Input, Reply, Role, RowItem, Store, Task, WindowFrame,
};
use serde_json::{Value, json};
use testkit::{Harness, root};

fn tree(h: &Harness) -> Option<WindowFrame> {
    h.frame().windows.into_iter().find(|w| w.is_panel && w.mode_line.name == "Files")
}

fn lines(h: &Harness) -> Vec<String> {
    tree(h).expect("tree").rows.into_iter().skip(1).map(|r| r.text).collect()
}

fn line(h: &Harness) -> String {
    let w = tree(h).expect("tree");
    w.rows[w.cursor.expect("cursor").row].text.trim().to_owned()
}

fn hint(h: &Harness) -> String {
    match h.frame().bottom {
        Bottom::Echo(s) => s,
        prompt => panic!("{prompt:?}"),
    }
}

fn prompt(h: &Harness) -> String {
    match h.frame().bottom {
        Bottom::Prompt { label, input, .. } => label + &input.text,
        echo => panic!("{echo:?}"),
    }
}

/// 本文のペインのバッファ。
fn shown(h: &Harness) -> String {
    let frame = h.frame();
    frame.windows.iter().find(|w| !w.is_panel).expect("text").mode_line.name.clone()
}

fn open(h: &mut Harness, names: &[&str]) {
    names.iter().for_each(|name| h.open(name, &format!("{name}|")));
}

/// `a.txt` を見ていて、ほかのファイルは閉じているプロジェクト。
fn project() -> Harness {
    let mut h = Harness::new("|test");
    open(&mut h, &["src/lib/one.rs", "src/two.rs", "a.txt"]);
    h.keys("C-c w");
    h
}

#[test]
fn folders_open_and_close() {
    let mut h = project();
    assert_eq!(lines(&h), ["  ▸ src", "    a.txt", "    test.txt"]);
    assert_eq!(line(&h), "a.txt", "今のファイルを選んでおく");
    h.keys("k Space");
    assert_eq!(lines(&h), ["  ▾ src", "    ▸ lib", "      two.rs", "    a.txt", "    test.txt"]);
    assert_eq!(line(&h), "▾ src");
    h.keys("l");
    assert_eq!(line(&h), "▸ lib", "開いていれば中へ");
    h.keys("Enter j");
    assert_eq!(line(&h), "one.rs", "Enter でも開く");
    h.keys("h");
    assert_eq!(line(&h), "▾ lib", "上のフォルダへ");
    h.keys("k h");
    assert_eq!((line(&h).as_str(), lines(&h).len()), ("▸ src", 3));
    h.keys("Space");
    assert_eq!(lines(&h)[2], "        one.rs", "中の開け閉めも覚えている");
}

#[test]
fn choosing_a_file_opens_it() {
    let mut h = project();
    h.keys("k Space j j Space");
    assert_eq!(shown(&h), "two.rs", "見るだけ");
    assert!(tree(&h).expect("tree").is_active);
    h.keys("Enter");
    assert_eq!((h.editor.buffer().name.as_str(), tree(&h).is_none()), ("two.rs", true));
}

#[test]
fn the_line_follows_the_text() {
    let mut h = project();
    h.keys("s C-x o");
    h.execute("switch-to-buffer", &["one.rs"]);
    assert_eq!(line(&h), "one.rs", "途中のフォルダも開ける");
}

#[test]
fn files_are_made_renamed_and_thrown_away() {
    let mut h = project();
    h.keys("k c");
    assert!(prompt(&h).starts_with("New file in "), "{}", prompt(&h));
    h.type_text("new.rs");
    h.keys("Enter");
    assert_eq!((h.editor.buffer().name.as_str(), h.text().as_str()), ("new.rs", ""));
    h.keys("C-c w");
    assert_eq!(line(&h), "new.rs");
    h.keys("c");
    h.type_text("two.rs");
    h.keys("Enter");
    assert!(h.message().starts_with("File already exists: "), "{}", h.message());

    h.keys("h R");
    assert_eq!(prompt(&h), "Rename src to: src");
    h.keys("C-a C-k");
    h.type_text("lib2");
    h.keys("Enter");
    assert_eq!(line(&h), "▾ lib2");
    let paths: Vec<_> = h.editor.buffers().filter_map(|(_, b)| b.path.clone()).collect();
    assert!(
        paths.contains(&root().join("lib2").join("lib").join("one.rs")),
        "中のバッファも付いて行く: {paths:?}"
    );
    assert!(paths.contains(&root().join("a.txt")));

    h.keys("d");
    assert_eq!(prompt(&h), "Move lib2 to the trash? (y or n) ");
    h.keys("n");
    assert_eq!(h.files.len(), 5);
    h.keys("d y");
    assert!(h.message().starts_with("Moved "), "{}", h.message());
    assert_eq!(lines(&h), ["    a.txt", "    test.txt"]);
}

#[test]
fn added_folders_are_remembered() {
    let mut h = project();
    let asked = |h: &Harness| {
        let last = h.effects.iter().rev().find_map(|e| match e {
            Effect::Remember { store: Store::State, key: "workspaceFolders", value } => Some(value.clone()),
            _ => None,
        });
        last.unwrap_or(Value::Null)
    };
    let src = root().join("src");
    h.keys("a C-a C-k");
    h.type_text(&src.to_string_lossy());
    h.keys("Enter");
    assert_eq!(asked(&h), json!([src]));
    assert_eq!(
        (line(&h).as_str(), lines(&h).as_slice()),
        ("▾ src", ["  ▸ lib", "    two.rs"].map(String::from).as_slice())
    );
    assert!(hint(&h).ends_with("src"), "{}", hint(&h));
    h.keys("d");
    assert_eq!((asked(&h), h.files.len()), (json!([]), 4), "足したフォルダは、外すだけで消さない");
    assert_eq!(lines(&h)[1], "    a.txt", "無くなれば、今のプロジェクト");

    let mut h = project();
    h.editor.restore(json!({ "workspaceFolders": [src] }).as_object().expect("object"));
    h.keys("q C-c w");
    assert_eq!(lines(&h), ["  ▸ lib", "    two.rs"]);
    h.command("close-workspace").keys("n");
    assert_eq!((asked(&h), h.message()), (json!([]), "Workspace closed"));
    assert_eq!(lines(&h)[1], "    a.txt");
}

#[test]
fn opening_a_folder_shows_it_here() {
    let mut h = Harness::new("|test");
    open(&mut h, &["src/lib/one.rs", "a.txt"]);
    h.keys("C-x C-f");
    h.type_text("src");
    h.keys("Enter");
    assert_eq!(line(&h), "▾ src");
    assert_eq!(lines(&h)[1], "    ▸ lib");
}

#[test]
fn what_changes_outside_is_shown() {
    let mut h = project();
    let watched = |h: &Harness| {
        h.effects.iter().rev().find_map(|e| match e {
            Effect::Watch(dirs) => Some(dirs.contains(&root().join("src").join("lib"))),
            _ => None,
        })
    };
    h.keys("k Space j Space q");
    h.write("b.txt", "");
    h.keys("C-c w");
    let _ = h.send(Input::Host(HostEvent::Touched));
    assert_eq!(lines(&h)[5], "    b.txt");
    assert_eq!(watched(&h), Some(true));
}

/// 調べている間にまた変わったら、答えが同じでも調べ直す。
#[test]
fn a_change_while_listing_is_not_missed() {
    let mut h = Harness::default();
    h.open("a.txt", "|");
    h.command("toggle-workspace-sidebar");
    let touch = |h: &mut Harness| _ = h.send(Input::Host(HostEvent::Touched));
    h.hold = true;
    touch(&mut h);
    touch(&mut h);
    let is_list = |e: &mut Effect| matches!(e, Effect::Start(_, Task::ListDir { .. }));
    let asked: Vec<_> = h.held.extract_if(.., is_list).collect();
    let [Effect::Start(request, _)] = asked[..] else { panic!("{asked:?}") };
    h.hold = false;
    h.write("b.txt", "");
    let old = Reply::Entries(vec![DirEntry { name: "a.txt".into(), is_dir: false }]);
    let _ = h.send(Input::Host(HostEvent::Reply { request, reply: old, done: true }));
    assert!(lines(&h).iter().any(|l| l.contains("b.txt")), "{:?}", lines(&h));
}

#[test]
fn a_folder_is_made_and_shown() {
    let mut h = project();
    h.keys("k C");
    assert!(prompt(&h).starts_with("New folder in "), "{}", prompt(&h));
    h.type_text("docs").keys("Enter");
    assert!(h.files.keys().any(|p| p.starts_with(root().join("src").join("docs"))));
    assert_eq!(line(&h), "▸ docs");
}

#[test]
fn the_folders_are_read_again_when_asked() {
    let mut h = project();
    h.write("b.txt", "");
    assert!(!lines(&h).iter().any(|l| l.contains("b.txt")));
    h.keys("g");
    assert!(lines(&h).iter().any(|l| l.contains("b.txt")), "{:?}", lines(&h));
}

#[test]
fn a_file_is_shown_beside_or_in_the_file_manager() {
    let mut h = project();
    h.keys("e");
    let asked = |e: &Effect| match e {
        Effect::Start(request, Task::Reveal(path)) if *path == root().join("a.txt") => Some(*request),
        _ => None,
    };
    let request = h.effects.iter().find_map(asked).expect("a request");
    h.answer_to(request, Reply::Done(Err("Cannot show it".into())), true);
    assert_eq!(h.message(), "Cannot show it", "できなければ、わけを言う");
    let panel = h.window();
    h.keys("j l");
    assert_eq!((shown(&h).as_str(), h.window()), ("test.txt", panel), "一覧を選んだまま見せる");
}

#[test]
fn dired_shows_the_folder_in_the_tree() {
    let mut h = project();
    h.command("toggle-workspace-sidebar");
    h.execute("dired", &[&root().join("src").to_string_lossy()]);
    assert_eq!(line(&h), "▾ src");
}

#[test]
fn a_name_that_cannot_be_given_changes_nothing() {
    let mut h = project();
    h.execute("switch-to-buffer", &["a.txt"]);
    h.keys("C-c w");
    let here = line(&h);
    // まだ書いていないファイルのバッファ
    h.editor.open(root().join("new.txt"));
    h.settle();
    h.execute("switch-to-buffer", &["a.txt"]);
    h.keys("C-c w R C-a C-k").type_text("new.txt").keys("Enter");
    assert!(h.message().starts_with("Another buffer is visiting "), "{}", h.message());
    assert_eq!((line(&h), h.disk("a.txt")), (here.clone(), "a.txt"));

    h.write("b.txt", "keep");
    h.command("tree-reload");
    assert!(lines(&h).contains(&"    b.txt".to_owned()), "{:?}", lines(&h));
    h.keys("R C-a C-k").type_text("b.txt").keys("Enter");
    assert!(h.message().starts_with("File already exists: "), "{}", h.message());
    assert_eq!(line(&h), here, "変えられなかったものを選んだまま");

    // あるものと同じ名前で作っても、そちらへは移らない
    h.keys("c").type_text("b.txt").keys("Enter");
    assert!(h.message().contains("already exists"), "{}", h.message());
    assert_eq!(line(&h), here);
}

#[test]
fn rows_tell_their_roles() {
    let mut h = project();
    h.keys("k Space");
    let rows = tree(&h).expect("tree").rows;
    let items: Vec<_> = rows.iter().filter_map(|r| Some((r.item?.role, r.depth))).collect();
    let (code, document) = (Role::File(FileKind::Code), Role::File(FileKind::Document));
    let folder = Role::Plain;
    assert_eq!(
        items,
        [(Role::Heading, 0), (folder, 1), (folder, 2), (code, 2), (document, 1), (document, 1)]
    );
    // 印の代わりに空けてある所は、いつも名前のすぐ前
    for row in rows.iter().filter(|r| matches!(r.item, Some(RowItem { role: Role::File(_), .. }))) {
        let blank = row.blank();
        assert!(row.text[..blank.end].trim().is_empty() && !row.text[blank.end..].starts_with(' '));
    }
    let text = h.frame().windows.into_iter().find(|w| !w.is_panel).expect("text");
    assert!(text.rows.iter().all(|r| r.item.is_none()), "本文の段に役割は無い");
}
