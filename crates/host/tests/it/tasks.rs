//! 裏の仕事と、その返事。

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use document::{Draw, Fault};
use editor::{Basis, Format, GrepQuery, Ink, Manuscript, OpenError, Page, Reply, SaveError, SaveGuard, Task};
use git::Operation;
use host::process::control::Control;
use host::worker::preview::engines::Engines;
use host::worker::preview::figures::load;
use host::worker::tasks;

/// 仕事が返した、返事の数と、最後のものか。
fn replies(task: &Task) -> Vec<bool> {
    let said = RefCell::new(Vec::new());
    tasks::run(task, None, &crate::stopped(), |_: Reply, done| said.borrow_mut().push(done));
    said.into_inner()
}

/// 途中までの結果や終わりの知らせを待つ人がいるので、始まる前に止めた仕事も、最後の返事を 1 つだけ返す。
#[test]
fn a_task_stopped_before_it_starts_still_answers_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a.txt"), "x").expect("write");
    let root = dir.path().to_owned();
    let query = GrepQuery {
        pattern: "x".into(),
        literal: true,
        case_sensitive: true,
        files: String::new(),
        dir: root.clone(),
    };
    let operation = Operation::Commit { message: "x".into() };
    let layout = paper::Layout { width: 210., height: 297., margin: 15., has_header: false };
    for task in [
        Task::Grep(query),
        Task::Git { root: root.clone(), is_trusted: true, operation },
        Task::Shell { dir: root.clone() },
        Task::Agent {
            connection: agent::Connection::Acp { line: "exit 1".into() },
            dir: root.clone(),
            opening: agent::Opening::default(),
        },
        Task::AgentPast { connection: agent::Connection::Acp { line: "exit 1".into() }, dir: root.clone() },
        Task::Translator,
        Task::ListFiles { dir: root.clone(), is_whole_project: true },
        Task::Compare { old: "a".into(), new: "b".into(), options: compare::Options::default() },
        Task::CompareFolders { old: root.clone(), new: root.clone() },
        typeset_task("# a"),
        Task::Plugin(plugin::Order::Load { dir: root.clone() }),
        Task::Print(page("a")),
        Task::ExportPdf { page: page("a"), layout, path: root.join("a.pdf"), guard: SaveGuard::Absent },
        Task::Stat(vec![root]),
    ] {
        assert_eq!(replies(&task), [true], "{task:?}");
    }
}

fn page(text: &str) -> Page {
    Page {
        manuscript: Manuscript::Text(text.into(), Format::Text),
        title: "a".into(),
        dir: None,
        tab_width: 4,
    }
}

/// 書いてよいかは、ブラウザを動かす前に確かめる。待たせてから断らない。
#[test]
fn an_export_is_refused_before_it_is_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("a.pdf");
    std::fs::write(&path, "mine").expect("write");
    let layout = paper::Layout { width: 210., height: 297., margin: 15., has_header: false };
    let task = Task::ExportPdf { page: page("a"), layout, path: path.clone(), guard: SaveGuard::Absent };
    let said = RefCell::new(None);
    // 止めてあるので、先に確かめていなければ、答えは「止めた」になる
    tasks::run(&task, None, &crate::stopped(), |reply, _| _ = said.replace(Some(reply)));
    assert!(matches!(said.into_inner(), Some(Reply::Saved(Err(SaveError::Conflict)))));
    assert_eq!(std::fs::read(&path).expect("read"), b"mine");
}

/// 使う人が選んでいないフォルダは、リンクの先がネットワークの上でないと分かるまで、触らない。
#[test]
fn a_folder_nobody_chose_is_followed_first() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a.txt"), "").expect("write");
    let list = |dir: PathBuf| {
        let said = RefCell::new(None);
        let task = Task::ListDir { dir, is_chosen: false };
        tasks::run(&task, None, &crate::stopped(), |reply, _| _ = said.replace(Some(reply)));
        said.into_inner()
    };
    assert!(matches!(list(dir.path().into()), Some(Reply::Entries(all)) if all.len() == 1));
    assert!(matches!(list(dir.path().join("none")), Some(Reply::Entries(all)) if all.is_empty()));
    assert!(matches!(list("//host/share".into()), Some(Reply::Withheld)));
}

/// 読み直しは、文字コードも改行もほどいた、ファイルの今の内容にする編集を返す。
#[test]
fn a_file_is_read_again_with_its_encoding() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("a.txt");
    std::fs::write(&path, b"a\r\n\x82\xa0\r\n").expect("write");
    let reload = |path: PathBuf| {
        let said = RefCell::new(Vec::new());
        let task = Task::Reload { path, basis: Basis { text: "a\nb\n".into(), seq: 1 } };
        tasks::run(&task, None, &Control::default(), |reply, done| said.borrow_mut().push((reply, done)));
        let mut said = said.into_inner();
        assert_eq!(said.iter().map(|(_, done)| *done).collect::<Vec<_>>(), [true]);
        let Some((Reply::Reloaded(read), _)) = said.pop() else { panic!("no reply") };
        read
    };
    let file = reload(path).expect("read");
    assert_eq!((file.content.text().to_string().as_str(), file.encoding.as_str()), ("a\nあ\n", "shift_jis"));
    assert!(matches!(reload(dir.path().join("none.txt")), Err(OpenError::NotFound)));
}

/// 仕事が途中で落ちても、頼んだ側は、来ない返事を待ち続けない。
#[test]
fn a_task_that_falls_over_still_answers() {
    fn last_of(task: &Task, work: impl FnOnce(&dyn Fn(Reply, bool))) -> Vec<(Reply, bool)> {
        let said = RefCell::new(Vec::new());
        tasks::to_the_end(task, |reply, done| said.borrow_mut().push((reply, done)), work);
        said.into_inner()
    }
    let task = typeset_task("# a");
    let entries = || Reply::Entries(Vec::new());
    let fell = last_of(&task, |send| {
        send(entries(), false);
        panic!("on purpose");
    });
    assert!(matches!(&fell[..], [(Reply::Entries(_), false), (Reply::Typeset { .. }, true)]), "{fell:?}");
    let fell_late = last_of(&task, |send| {
        send(entries(), true);
        panic!("on purpose");
    });
    assert!(matches!(&fell_late[..], [(Reply::Entries(_), true)]), "返事は 1 度だけ: {fell_late:?}");
    assert!(matches!(&last_of(&task, |send| send(entries(), true))[..], [(Reply::Entries(_), true)]));

    // 受け手がいつも待っている形で返す。知らない形だと、捨てられて待ち続ける
    let root = PathBuf::from("/a");
    let compare = Task::Compare { old: "a".into(), new: "b".into(), options: compare::Options::default() };
    let fallen = |task| last_of(&task, |_| panic!("on purpose")).pop().expect("a reply").0;
    assert!(matches!(fallen(compare), Reply::Compared(Err(_))));
    assert!(matches!(fallen(Task::Load { path: root.clone() }), Reply::Loaded(Err(_))));
    let basis = Basis { text: "a".into(), seq: 1 };
    assert!(matches!(fallen(Task::Reload { path: root.clone(), basis }), Reply::Reloaded(Err(_))));
    assert!(
        matches!(fallen(Task::Stat(vec![root.clone(), root])), Reply::States(states) if states.len() == 2)
    );
}

/// ファイルを読み書きする列は、1 つ落ちても、答えを返して続ける。
#[test]
fn a_job_that_falls_over_becomes_a_failure() {
    assert_eq!(tasks::answer_of(|| Ok(1), Err), Ok(1));
    let fell = tasks::answer_of(|| panic!("on purpose"), Err::<i32, String>);
    assert_eq!(fell, Err("Something went wrong inside the editor".into()));
}

fn typeset_task(source: &str) -> Task {
    typeset_as(Format::Markdown, source, None)
}

fn typeset_as(format: Format, source: &str, dir: Option<PathBuf>) -> Task {
    let manuscript = Manuscript::Text(source.into(), format);
    Task::Typeset { manuscript, ink: ink(), dir, drawings: Arc::default() }
}

fn ink() -> Ink {
    let (background, foreground) = (style::Color(0xff), style::Color(0xffff_ffff));
    Ink { background, foreground, is_dark: true, font: String::new(), size: 14. }
}

fn typeset(source: &str) -> editor::Sheet {
    sheet_of(&typeset_task(source))
}

fn sheet_of(task: &Task) -> editor::Sheet {
    let found = RefCell::new(None);
    tasks::run(task, None, &Control::default(), |reply, _| {
        if let Reply::Typeset { sheet, .. } = reply {
            found.replace(Some(*sheet));
        }
    });
    found.into_inner().expect("a sheet")
}

/// HTML も、コードの色と、フォルダの画像と、書き込まれた画像まで、同じ道を通る。
#[test]
fn a_page_goes_all_the_way_to_a_sheet() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a.svg"), "<svg width='6' height='5'/>").expect("write");
    let gif = "DATA:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7\n";
    let source = format!(
        "<h1 id=a>A</h1>\r\n<pre class=language-rust>\"text\"</pre>\r\n<img src=a.svg>\r\n<p><img src='{gif}'></p>\r\n\
         <img src=none.png alt=words><p><a href='#a'>b</a>"
    );
    let sheet = sheet_of(&typeset_as(Format::Html, &source, Some(dir.path().to_owned())));
    assert_eq!(sheet.text, "A\n\n\"text\"\n\n\n\n\n\nCannot find none.png\n\nwords\n\nb");
    assert_eq!(sheet.form.pictures.iter().map(|(_, p)| p.width).collect::<Vec<_>>(), [6., 1.]);
    assert_eq!(sheet.form.anchors, [("a".to_owned(), 0)]);
    assert_eq!(sheet.form.sources.iter().map(|(_, line)| *line).collect::<Vec<_>>(), [0, 1, 2, 3, 5]);
    assert!(
        sheet
            .spans
            .iter()
            .any(|(at, face)| *face == style::Face::String && sheet.text[at.clone()] == *"\"text\"")
    );
}

/// 言葉は、名前でも拡張子でも書ける。知らない言葉は、色を付けずに出す。
#[test]
fn code_blocks_are_colored_by_their_language() {
    for language in ["rust", "RS", "Rust", "js", "python"] {
        let sheet = typeset(&format!("- a\n\n  ```{language}\n  \"text\"\n  ```\n"));
        let is_text = |at: &std::ops::Range<usize>| &sheet.text[at.clone()] == "\"text\"";
        let colored = sheet.spans.iter().any(|(at, face)| *face == style::Face::String && is_text(at));
        assert!(colored, "{language}: {:?}", sheet.spans);
    }
    assert!(typeset("```nothing\n\"text\"\n```\n").spans.is_empty());
}

/// 道具がどう失敗しても、理由になって返る。
#[test]
fn an_engine_cannot_break_the_preview() {
    fn good(source: &str, _: &Ink) -> Result<String, Fault> {
        Ok(format!("<svg width='{source}' height='5'><image href='//host/a'/></svg>"))
    }
    fn stops(_: &str, _: &Ink) -> Result<String, Fault> {
        panic!("a bug of the engine")
    }
    fn empty(_: &str, _: &Ink) -> Result<String, Fault> {
        Ok(String::new())
    }
    let engines = Engines(&[("good", good), ("stops", stops), ("empty", empty)]);
    let draw = |language: &str, source: &str| engines.draw(language, source, &ink());
    let picture = draw("good", "7").expect("a picture");
    assert_eq!((picture.width, load(&picture).expect("bytes").windows(4).any(|b| b == b"host")), (7., false));
    let is_engine = |fault: Result<_, _>| matches!(fault, Err(Fault::Engine(_)));
    assert!(is_engine(draw("stops", "a")) && is_engine(draw("empty", "a")) && is_engine(draw("none", "a")));
    assert!(matches!(draw("good", &"a".repeat(100_000)), Err(Fault::Source(_))));
    assert!(engines.knows("good") && !engines.knows("none"));
}

/// 見せられなかったら、わけを返す。
#[test]
fn what_cannot_be_shown_tells_why() {
    let said = RefCell::new(Vec::new());
    let task = Task::Reveal("a.txt".into());
    tasks::run(&task, None, &Control::default(), |reply, done| said.borrow_mut().push((reply, done)));
    let said = said.into_inner();
    let [(Reply::Done(Err(reason)), true)] = said.as_slice() else { panic!("{said:?}") };
    assert!(reason.starts_with("Cannot show a.txt: "), "{reason}");
}

/// 設定のフォルダが分からなければ、エンジンを探さずに、わけを返す。
#[test]
fn a_translator_without_a_home_tells_why() {
    const AGAIN: &str = "ELECXIDE_TEST_AGAIN";
    if std::env::var_os(AGAIN).is_some() {
        let said = RefCell::new(Vec::new());
        tasks::run(&Task::Translator, None, &crate::stopped(), |reply, _| said.borrow_mut().push(reply));
        let said = said.into_inner();
        assert!(matches!(&*said, [Reply::Ended(Err(reason))] if reason.contains("home folder")), "{said:?}");
        return;
    }
    let mut again = std::process::Command::new(std::env::current_exe().expect("this program"));
    again.args(["--exact", "tasks::a_translator_without_a_home_tells_why"]).env(AGAIN, "1");
    ["HOME", "USERPROFILE", "APPDATA", "XDG_CONFIG_HOME"].iter().for_each(|name| _ = again.env(name, "here"));
    let output = again.output().expect("run");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success() && said.contains("1 passed"), "{said}");
}
