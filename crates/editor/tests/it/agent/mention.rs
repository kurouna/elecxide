//! 依頼に、ファイルの名前とエージェントのコマンドを書き入れる。

use std::path::PathBuf;

use agent::{Choice, Event};
use editor::{Bottom, Effect, FileList, Input, Order, Reply, Request, Task};
use testkit::{Harness, root};

use super::folder::workspace;
use super::{TOGGLE, hear, message, ready, started, trusting};

fn listing(h: &Harness) -> Vec<(Request, PathBuf)> {
    let list = |effect: &Effect| match effect {
        Effect::Start(request, Task::ListFiles { dir, is_whole_project: false }) => {
            Some((*request, dir.clone()))
        }
        _ => None,
    };
    h.effects.iter().filter_map(list).collect()
}

fn listed(h: &mut Harness, names: &[&str]) {
    came(h, names, false);
}

fn came(h: &mut Harness, names: &[&str], is_cut: bool) {
    let (request, dir) = listing(h).pop().expect("a listing");
    let files = names.iter().map(|name| (*name).to_owned()).collect();
    h.answer_to(request, Reply::Files(FileList { root: dir, files, is_cut }), true);
}

fn notice(h: &Harness) -> Option<String> {
    let Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("no question") };
    notice
}

fn label(h: &Harness) -> Option<String> {
    h.editor.prompt().map(|(label, _)| label.to_owned())
}

const FILE: &str = "Mention file: ";
const COMMAND: &str = "Command of the agent: ";

fn offer(h: &mut Harness, names: &[&str]) {
    let command =
        |name: &&str| Choice { id: (*name).into(), name: (*name).into(), about: format!("Does\n{name}") };
    hear(h, vec![Event::Commands(names.iter().map(command).collect())]);
}

/// 開くのは、行の頭か、空白の後だけ。どこでも、打った文字は入る。
#[test]
fn a_name_starts_only_after_a_space() {
    for (before, opens) in [
        ("", true),
        ("see ", true),
        ("see\t", true),
        ("見て\u{3000}", true),
        ("one\n", true),
        ("user", false),
        ("これは", false),
        ("(", false),
    ] {
        let mut h = ready();
        h.type_text(before).keys("@");
        assert_eq!(label(&h).as_deref(), opens.then_some(FILE), "{before:?}");
        assert_eq!(message(&h), format!("{before}@"));
        h.keys("C-g");
        assert_eq!((label(&h), message(&h)), (None, format!("{before}@")), "やめても、打った文字は残る");
        // どこでも開くキー
        let mut h = ready();
        h.type_text(before).keys("C-c @");
        assert_eq!((label(&h).as_deref(), message(&h)), (Some(FILE), format!("{before}@")));
    }
}

#[test]
fn the_chosen_name_takes_the_place_of_the_sign() {
    for (name, written) in [
        ("src/main.rs", "@src/main.rs "),
        ("my file.rs", "@\"my file.rs\" "),
        ("全角\u{3000}名.txt", "@\"全角\u{3000}名.txt\" "),
    ] {
        let mut h = ready();
        h.type_text("see ok").keys("C-b C-b @");
        listed(&mut h, &["other.txt", name]);
        h.keys("Down Enter").type_text("!");
        assert_eq!(message(&h), format!("see {written}!ok"));
        h.keys("C-/ C-/");
        assert_eq!(message(&h), "see @ok", "1 度で、打った文字に戻る");
    }
}

/// 名前の一部で絞り込む。届く前は選べない。
#[test]
fn names_are_narrowed_as_in_the_project() {
    let mut h = ready();
    h.keys("@").type_text("main").keys("Enter");
    assert_eq!((label(&h).as_deref(), message(&h).as_str()), (Some(FILE), "@"));
    listed(&mut h, &["src/lib.rs", "src/main.rs"]);
    h.keys("Enter");
    assert_eq!(message(&h), "@src/main.rs ");
    let mut h = ready();
    h.keys("@");
    listed(&mut h, &[]);
    assert_eq!(notice(&h).as_deref(), Some("[No files found in this folder]"));
    let mut h = ready();
    h.keys("@");
    came(&mut h, &["a.rs", "b.rs"], true);
    assert_eq!(notice(&h).as_deref(), Some("[first 2 files]"));
}

/// 名前のつもりでなかったもの。打った文字を捨てない。
#[test]
fn what_is_no_name_is_written_as_typed() {
    for typed in ["dataclass", "types/node", "two words"] {
        let mut h = ready();
        h.keys("@");
        listed(&mut h, &["a.rs"]);
        h.type_text(typed).keys("Enter");
        assert_eq!((label(&h), message(&h)), (None, format!("@{typed} ")));
    }
    let mut h = ready();
    offer(&mut h, &["review"]);
    h.keys("/").type_text("usr/bin").keys("Enter");
    assert_eq!((label(&h), message(&h).as_str()), (None, "/usr/bin "));
    // 何も打たなければ、印だけが残る
    let mut h = ready();
    h.keys("@");
    listed(&mut h, &[]);
    h.keys("Enter");
    assert_eq!((label(&h), message(&h).as_str()), (None, "@"));
}

/// 並べるのは、会話のフォルダの中。本文のファイルのフォルダではない。始める前に足したら、フォルダはもう変わらない。
#[test]
fn the_files_are_of_the_folder_of_the_conversation() {
    let mut h = workspace(&["inner", "lib"]);
    h.open("inner/a.rs", "|");
    h.command(TOGGLE).keys("y");
    hear(&mut h, vec![Event::Ready]);
    h.keys("C-x o");
    h.open("lib/b.rs", "|");
    let window = super::panes(&h).last().expect("the message").id;
    let _ = h.send(Input::Click { window, x: 0., y: 0.5, extend: false, clicks: 1 });
    h.keys("@");
    assert_eq!(listing(&h).last().map(|(_, dir)| dir.clone()), Some(root().join("inner")));
}

/// 始める前に足しても、フォルダは留まる。消せば、また見ているものに従う。
#[test]
fn a_mention_keeps_the_folder() {
    for is_erased in [false, true] {
        let mut h = workspace(&["app", "lib"]);
        h.open("app/a.rs", "|");
        // 起こさずに、書く所だけを出す
        h.command("agent-add-context").keys("C-x h Delete @");
        listed(&mut h, &["a.rs"]);
        h.keys("Enter");
        assert!(started(&h).is_empty());
        if is_erased {
            h.keys("C-x h Delete");
        }
        h.keys("C-x o");
        h.open("lib/b.rs", "|");
        let window = super::panes(&h).last().expect("the message").id;
        let _ = h.send(Input::Click { window, x: 0., y: 0.5, extend: false, clicks: 1 });
        h.keys("C-e").type_text("go").keys("Enter y");
        let expected = root().join(if is_erased { "lib" } else { "app" });
        assert_eq!(started(&h)[0].2, expected, "{is_erased}");
    }
}

/// `my dir` で、`name` を `@` で足した所。`before` と `after` が、そのすぐ前と後に付く。
fn mentioned(before: &str, name: &str, after: &str) -> Harness {
    let mut h = workspace(&["my dir", "lib"]);
    h.open("my dir/a.rs", "|");
    h.command(TOGGLE).keys("y");
    hear(&mut h, vec![Event::Ready]);
    h.type_text(before).keys("C-c @");
    h.write(&format!("my dir/{name}"), "x");
    listed(&mut h, &[name]);
    // 付いた空白を消して続ける
    h.keys("Enter Backspace").type_text(after).keys("C-x o");
    h
}

/// `lib` で始め直し、`file` を開いて書き換え、送ろうとする。
fn moved_to_lib(h: &mut Harness) -> String {
    h.open("lib/b.rs", "|");
    h.command("agent-new-conversation").keys("y");
    hear(h, vec![Event::Ready]);
    message(h)
}

fn full(name: &str) -> String {
    root().join("my dir").join(name).display().to_string().replace('\\', "/")
}

/// 足した名前は、別のフォルダで始め直しても、同じファイルを指す。囲みも付け直す。送る前に保存もする。
///
/// 日本語は、名前のすぐ前にも後にも続く。
#[test]
fn a_mention_is_known_whatever_is_around_it() {
    for (before, name, after) in [
        ("", "c.rs", " go"),
        ("これは", "c.rs", "を見て"),
        ("これは", "c d.rs", "を見て"),
        ("これは", "c d.rs", "and"),
        ("(", "c.rs", ")"),
        ("x", "c.rs", "."),
    ] {
        let mut h = mentioned(before, name, after);
        let text = moved_to_lib(&mut h);
        assert_eq!(text, format!("{before}@\"{}\"{after}", full(name)));
        h.keys("C-x o");
        h.open(&format!("my dir/{name}"), "|x");
        h.type_text("changed").command("agent-send");
        let expected = format!("Save {name} first");
        assert!(label(&h).is_some_and(|label| label.starts_with(&expected)), "{text}: {:?}", label(&h));
    }
    // 続きを打つと、別の名前
    for after in ["x", "/b", "-b", "_b", ".bak"] {
        let mut h = mentioned("", "c.rs", after);
        assert_eq!(moved_to_lib(&mut h), format!("@c.rs{after}"));
    }
}

/// 開いていても、閉じても、後で開いても、名前を変えても、同じファイルを指す。
#[test]
fn a_mention_follows_the_file() {
    for (is_opened, is_renamed, is_closed) in
        [(true, false, true), (true, true, false), (true, true, true), (false, true, false)]
    {
        let mut h = mentioned("", "c.rs", " go");
        if is_opened {
            h.open("my dir/c.rs", "|x");
        }
        if is_renamed {
            h.open("my dir/c.rs", "|x");
            h.execute("rename-visited-file", &[&root().join("my dir").join("d.rs").to_string_lossy()]);
        }
        if is_closed {
            h.keys("C-x k Enter");
        }
        let name = if is_renamed { "d.rs" } else { "c.rs" };
        let case = format!("{is_opened} {is_renamed} {is_closed} {}", h.message());
        assert_eq!(moved_to_lib(&mut h), format!("@\"{}\" go", full(name)), "{case}");
    }
}

#[test]
fn a_sign_that_is_not_typed_alone_opens_nothing() {
    let mut h = ready();
    h.keys("C-u 3 @");
    assert_eq!((label(&h), message(&h).as_str()), (None, "@@@"));
    let mut h = ready();
    h.keys("C-u 3 C-c @");
    assert_eq!((label(&h).as_deref(), message(&h).as_str()), (Some(FILE), "@"));
    // 選んだ所は、打った文字と替わる
    let mut h = ready();
    h.type_text("a bc").keys("C-b C-b C-SPC C-e @");
    assert_eq!((label(&h).as_deref(), message(&h).as_str()), (Some(FILE), "a @"));
    // 貼り付けや変換で入ったもの
    let mut h = ready();
    let _ = h.send(Input::Text("＠".into()));
    let _ = h.send(Input::Text("／".into()));
    assert_eq!((label(&h), message(&h).as_str()), (None, "＠／"));
    // 探している間は、探す文字
    let mut h = ready();
    h.type_text("x @").keys("C-g C-a C-s @");
    assert_eq!((label(&h), message(&h).as_str()), (None, "x @"));
}

/// 依頼を書く所でだけ。会話や本文に書き込まない。
#[test]
fn it_works_only_in_the_message() {
    for command in ["agent-mention-file", "agent-insert-command"] {
        let mut h = ready();
        h.command(TOGGLE);
        h.command(command);
        assert_eq!(
            (h.message(), h.text()),
            ("Use this in the message for the coding agent", "one\ntwo\n".into())
        );
        let mut h = trusting();
        h.command(command);
        assert_eq!(h.message(), "Use this in the message for the coding agent");
    }
}

#[test]
fn a_command_starts_the_message() {
    let mut h = ready();
    let long = "x".repeat(81);
    offer(&mut h, &["review", "plan", "bad name", "hid\u{200b}den", "", "review", &long]);
    h.keys("/");
    assert_eq!(label(&h).as_deref(), Some(COMMAND));
    let Bottom::Prompt { popup, .. } = h.frame().bottom else { panic!("no question") };
    assert_eq!(popup.items.iter().map(|item| item.trim()).collect::<Vec<_>>(), ["review", "plan"]);
    let about: Vec<_> = popup.notes.iter().map(|[about, _]| about.as_str()).collect();
    assert_eq!(about, ["Does review", "Does plan"]);
    h.type_text("pl").keys("Enter");
    assert_eq!(message(&h), "/plan ");
    // 途中では、ただの文字
    h.keys("/").type_text("b").keys("C-a Enter");
    assert_eq!(label(&h), None);
    let mut h = ready();
    offer(&mut h, &["review"]);
    h.keys("S-Enter /");
    assert_eq!((label(&h), message(&h).as_str()), (None, "\n/"), "2 行目の頭も、途中");
    h.keys("C-c /");
    assert_eq!((h.message(), message(&h).as_str()), ("A command goes at the start of a message", "\n/"));
}

/// 教わっていなければ、ただの文字。終わった相手のものは、もう選べない。
#[test]
fn without_commands_a_slash_is_a_slash() {
    let mut h = ready();
    h.keys("/");
    assert_eq!((label(&h), message(&h).as_str()), (None, "/"));
    h.keys("Backspace C-c /");
    assert_eq!((h.message(), message(&h).as_str()), ("Claude has not offered any commands", ""));
    offer(&mut h, &["review"]);
    h.keys("C-c /");
    assert_eq!((label(&h).as_deref(), message(&h).as_str()), (Some(COMMAND), "/"));
    h.keys("C-g Backspace");
    super::end(&mut h, Ok(()));
    h.keys("C-c /");
    assert_eq!(h.message(), "The agent is not running: send a message to start it");
}

/// `text` を送り、待たせる。初めの字で開く一覧は閉じる。
fn waits(h: &mut Harness, text: &str) {
    let (first, rest) = text.split_at(1);
    h.type_text(first);
    if label(h).is_some() {
        h.keys("C-g");
    }
    h.type_text(rest).keys("Enter");
}

/// 尋ねている間に、待たせた依頼が書く所に戻っても、打った所に書く。同じ字で始まる依頼でも、間違えない。
#[test]
fn what_comes_back_meanwhile_is_not_overwritten() {
    for waiting in ["b", "@b.rs fix", "/b"] {
        let mut h = ready();
        h.type_text("a").keys("Enter");
        waits(&mut h, waiting);
        h.type_text("see ").keys("@");
        listed(&mut h, &["a.rs"]);
        super::end(&mut h, Err("gone".into()));
        assert_eq!(message(&h), format!("{waiting}\n\nsee @"));
        h.keys("Enter").type_text("!");
        assert_eq!(message(&h), format!("{waiting}\n\nsee @a.rs !"));
        // もう先頭ではない
        let mut h = ready();
        offer(&mut h, &["plan"]);
        h.type_text("a").keys("Enter");
        waits(&mut h, waiting);
        h.keys("/");
        assert_eq!(label(&h).as_deref(), Some(COMMAND));
        super::end(&mut h, Err("gone".into()));
        h.keys("Enter");
        assert_eq!(h.message(), "A command goes at the start of a message");
        assert_eq!(message(&h), format!("{waiting}\n\n/"));
    }
}

/// 一覧を開いたまま別のペインへ移っても、そこには書かない。
#[test]
fn another_pane_is_not_written_to() {
    let mut h = ready();
    h.keys("@");
    listed(&mut h, &["a.rs"]);
    let window = h.frame().windows.iter().find(|w| !w.is_panel).expect("a text").id;
    let _ = h.send(Input::Click { window, x: 0., y: 0.5, extend: false, clicks: 1 });
    h.keys("Enter");
    let other = h.editor.windows().view(window).expect("a view").buffer;
    let text = h.editor.buffer_of(other).expect("a buffer").text().to_string();
    assert!(!text.contains('@'), "{text}");
    assert!(["@", "@a.rs "].contains(&&*message(&h)), "{}", message(&h));
}

/// 折り返しで字下げが付くと、`@` の入る所が動く。
#[test]
fn a_line_that_wraps_moves_the_sign() {
    let mut h = ready();
    h.command("auto-fill-mode").type_text("- ").type_text(&"word ".repeat(14)).type_text("wordy");
    h.keys("C-c @");
    listed(&mut h, &["a.rs"]);
    h.keys("Enter");
    assert!(message(&h).ends_with("@a.rs "), "{}: {}", h.message(), message(&h));
}

/// 開けないわけを伝える。文字は入る。
#[test]
fn why_no_names_are_offered_is_told() {
    let mut h = trusting();
    h.command("agent-add-context").keys("C-x h Delete C-x o");
    h.write("other/b.rs", "x");
    h.hold = true;
    h.execute("find-file", &["other/b.rs"]);
    h.reply_once();
    let window = super::panes(&h).last().expect("the message").id;
    let _ = h.send(Input::Click { window, x: 0., y: 0.5, extend: false, clicks: 1 });
    h.keys("@");
    assert_eq!((label(&h), message(&h).as_str()), (None, "@"));
    assert_eq!(h.message(), "Still looking at this folder: try again");
}

/// マクロでも、同じものを選ぶ。
#[test]
fn a_macro_chooses_it_again() {
    let mut h = ready();
    h.keys("C-x ( @");
    listed(&mut h, &["a.rs", "b.rs"]);
    h.type_text("b").keys("Enter C-x )");
    assert_eq!(message(&h), "@b.rs ");
    h.keys("C-x e");
    listed(&mut h, &["a.rs", "b.rs"]);
    assert_eq!(message(&h), "@b.rs @b.rs ");
}

/// 送るのは文字だけ。
#[test]
fn only_the_words_are_sent() {
    let mut h = ready();
    h.keys("@");
    listed(&mut h, &["a.rs"]);
    h.keys("Enter").type_text("fix").keys("Enter");
    let request = started(&h)[0].0;
    let sent = h.effects.iter().filter(|e| matches!(e, Effect::Tell(r, Order::Agent(agent::Order::Say(text))) if *r == request && text == "@a.rs fix"));
    assert_eq!(sent.count(), 1);
}

/// 足した後で開いて書き換えたファイルも、フォルダの外にあっても、送る前に保存するか尋ねる。名前を変えれば、書いた名前も替わる。
#[test]
fn a_mentioned_file_opened_later_is_known() {
    let mut h = workspace(&["my dir", "lib"]);
    h.open("my dir/a.rs", "|");
    h.command(TOGGLE).keys("y");
    hear(&mut h, vec![Event::Ready]);
    h.keys("@");
    h.write("my dir/c.rs", "x");
    listed(&mut h, &["c.rs"]);
    h.keys("Enter C-x o");
    h.open("lib/b.rs", "|");
    h.command("agent-new-conversation").keys("y");
    hear(&mut h, vec![Event::Ready]);
    h.keys("C-x o");
    h.open("my dir/c.rs", "|x");
    h.type_text("changed");
    h.command("agent-send");
    assert!(label(&h).is_some_and(|label| label.starts_with("Save c.rs first")), "{:?}", label(&h));
}

/// 新しい会話は、前の相手のコマンドを見せない。後から届いたものと入れ替わる。
#[test]
fn commands_are_of_the_agent_now_running() {
    let mut h = ready();
    offer(&mut h, &["review"]);
    offer(&mut h, &["plan"]);
    h.keys("/").type_text("rev").keys("Enter");
    assert_eq!((label(&h), message(&h).as_str()), (None, "/rev "), "もう無いので、打ったまま");
    h.keys("C-x h Delete").execute("set-agent", &["Codex"]).command("agent-new-conversation").keys("/");
    assert_eq!((label(&h), message(&h).as_str()), (None, "/"));
}

/// 書いた後に名前を変えたファイルは、送るときの名前で伝える。
#[test]
fn a_file_renamed_after_it_was_mentioned_is_sent_by_its_new_name() {
    let mut h = mentioned("", "c.rs", " go");
    h.open("my dir/c.rs", "|x");
    h.execute("rename-visited-file", &[&root().join("my dir").join("d.rs").to_string_lossy()]);
    h.keys("C-c i C-c i").command("agent-send");
    let sent = super::told(&h);
    assert!(
        format!("{sent:?}").contains("d.rs") && !format!("{sent:?}").contains("c.rs"),
        "{sent:?} {}",
        h.message()
    );
}

/// 待たせている間に名前を変えても、送るのは今の名前。取り戻しても、後を追う。
#[test]
fn a_waiting_message_follows_the_file() {
    for is_taken_back in [false, true] {
        let mut h = workspace(&["my dir"]);
        h.open("my dir/a.rs", "|");
        h.command(TOGGLE).keys("y");
        hear(&mut h, vec![Event::Ready]);
        h.type_text("first").keys("Enter C-c @");
        h.write("my dir/c.rs", "x");
        listed(&mut h, &["c.rs"]);
        h.keys("Enter").type_text("go").keys("Enter");
        // 後から書いたものに名前が無くても、忘れない
        h.type_text("more").keys("Enter C-x o");
        h.open("my dir/c.rs", "|x");
        h.execute("rename-visited-file", &[&root().join("my dir").join("d.rs").to_string_lossy()]);
        h.keys("C-c i");
        if is_taken_back {
            h.command("agent-stop");
            assert!(message(&h).contains("go"), "{}", message(&h));
        }
        hear(&mut h, vec![super::finished()]);
        if is_taken_back {
            h.command("agent-send");
        }
        let sent = format!("{:?}", super::told(&h).last());
        assert!(sent.contains("@d.rs go") && !sent.contains("c.rs"), "{is_taken_back} {sent}");
    }
}

/// 名前を変えた後に、同じ名前の別のファイルができても、それぞれの依頼が選んだものを指す。
#[test]
fn each_waiting_message_keeps_its_own_file() {
    for is_taken_back in [false, true] {
        let mut h = workspace(&["my dir"]);
        h.open("my dir/a.rs", "|");
        h.command(TOGGLE).keys("y");
        hear(&mut h, vec![Event::Ready]);
        h.type_text("first").keys("Enter");
        let pick = |h: &mut Harness, then: &str| {
            h.keys("C-c @");
            h.write("my dir/c.rs", "x");
            listed(h, &["c.rs"]);
            h.keys("Enter").type_text(then).keys("Enter");
        };
        pick(&mut h, "one");
        h.keys("C-x o");
        h.open("my dir/c.rs", "|x");
        h.execute("rename-visited-file", &[&root().join("my dir").join("d.rs").to_string_lossy()]);
        h.keys("C-c i");
        pick(&mut h, "two");
        if is_taken_back {
            h.command("agent-stop");
            assert_eq!(message(&h), "@d.rs one\n\n@c.rs two");
            hear(&mut h, vec![super::finished()]);
            h.command("agent-send");
        } else {
            hear(&mut h, vec![super::finished()]);
            hear(&mut h, vec![super::finished()]);
        }
        let sent = format!("{:?}", super::told(&h));
        assert!(sent.contains("@d.rs one") && sent.contains("@c.rs two"), "{is_taken_back} {sent}");
    }
}
