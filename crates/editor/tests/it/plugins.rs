//! プラグインのコマンド。動かす仕組みの代わりに、試験が返事をする。
//!
//! 元: elecxzy src/plugins/PluginHost.{test,load.test}.ts

use std::sync::Arc;
use std::time::Duration;

use constants::plugin::MAX_INPUT_BYTES;
use editor::{Effect, Input, Outcome, Reply, Request, Task};
use plugin::{Answer, Brake, Change, Command, Found, Manifest, Order, Output, Program};
use settings::Settings;
use testkit::{Harness, SIZES};

#[derive(Debug)]
struct Fake;

impl Program for Fake {
    fn describe(&self, _: &Brake) -> Result<Manifest, String> {
        Err("not called".into())
    }

    fn run(&self, _: &plugin::Input, _: &Brake) -> Result<Output, String> {
        Err("not called".into())
    }
}

/// 有効にして、まだ読んでいない。
fn enabled(marked: &str) -> Harness {
    let mut h = Harness::with_settings(Settings { enable_plugins: true, ..Settings::default() });
    h.open("test.txt", marked);
    h
}

/// `shout` と `whisper` のコマンドがある。
fn harness(marked: &str) -> Harness {
    let mut h = enabled(marked);
    load(&mut h, vec![found("loud.wasm", &["shout", "whisper"])]);
    h
}

pub fn found(file: &str, commands: &[&str]) -> Found {
    let command = |name: &&str| Command { name: (*name).into(), description: format!("Do {name}") };
    let commands = commands.iter().map(command).collect();
    let manifest = Manifest { name: "Loud".into(), version: "1.0".into(), commands };
    Found { file: file.into(), plugin: Ok((manifest, Arc::new(Fake))) }
}

/// 裏に頼んだことのうち、プラグインのもの。
fn orders(h: &mut Harness) -> Vec<(Request, Order)> {
    let is_order = |e: &mut Effect| matches!(e, Effect::Start(_, Task::Plugin(_)));
    let orders = h.effects.extract_if(.., is_order).map(|e| match e {
        Effect::Start(request, Task::Plugin(order)) => (request, order),
        _ => unreachable!(),
    });
    orders.collect()
}

fn load(h: &mut Harness, found: Vec<Found>) {
    let mut orders = orders(h);
    let Some((request, Order::Load { .. })) = orders.pop() else { panic!("{orders:?}") };
    h.answer_to(request, Reply::Plugin(Answer::Loaded(Ok(found))), true);
}

/// 頼まれた実行。
fn asked(h: &mut Harness) -> (Request, plugin::Input) {
    match orders(h).pop() {
        Some((request, Order::Run { input, .. })) => (request, *input),
        other => panic!("{other:?}"),
    }
}

fn answer(h: &mut Harness, request: Request, ran: Result<Change, String>) {
    h.answer_to(request, Reply::Plugin(Answer::Ran(ran)), true);
}

/// 返す JSON を書いて、確かめも通す。
fn say(h: &mut Harness, (request, input): (Request, plugin::Input), json: &str) {
    let output = Output::from_json(json).expect("json");
    answer(h, request, output.check(&input, &Brake::default()));
}

fn names(h: &Harness) -> Vec<&'static str> {
    let is_added = |name: &&str| ["shout", "whisper", "yell"].contains(name);
    h.editor.commands().iter().map(|c| c.name).filter(is_added).collect()
}

#[test]
fn nothing_is_read_while_plugins_are_off() {
    let mut h = Harness::new("|");
    h.type_text("a").command("reload-plugins");
    assert_eq!(h.message(), "Plugins are disabled (M-x enable-plugins)");
    h.command("debug-plugins");
    assert!(h.text().contains("Plugins are disabled"), "{}", h.text());
    assert_eq!(orders(&mut h).len(), 0);
}

#[test]
fn plugins_are_read_once_at_the_start_and_only_problems_are_told() {
    let mut h = enabled("|");
    h.type_text("a");
    load(&mut h, vec![found("a.wasm", &["shout"])]);
    assert_eq!((h.message(), names(&h)), ("", vec!["shout"]));
    h.type_text("a");
    assert_eq!(orders(&mut h).len(), 0);

    let mut h = enabled("|");
    load(&mut h, vec![Found { file: "b.wat".into(), plugin: Err("expected `(`\n --> 1:2".into()) }]);
    assert_eq!(h.message(), "0 plugins loaded — 1 issue: b.wat: expected `(` --> 1:2");
}

#[test]
fn turning_plugins_on_and_off_adds_and_removes_their_commands() {
    let mut h = Harness::new("|a");
    h.command("enable-plugins");
    load(&mut h, vec![found("a.wasm", &["shout"])]);
    assert_eq!((h.message(), names(&h)), ("1 plugin loaded", vec!["shout"]));
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Remember { key: "enablePlugins", .. })));
    h.command("shout");
    let (request, _) = asked(&mut h);
    h.command("disable-plugins");
    assert_eq!((h.message(), names(&h)), ("Plugins disabled", vec![]));
    assert!(
        h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == request)),
        "動いているものも止める"
    );
    h.command("toggle-plugins");
    load(&mut h, vec![found("a.wasm", &["shout"])]);
    assert_eq!(names(&h), ["shout"]);
}

/// 問いの途中で試しに見せる値では、読みも捨てもしない。
#[test]
fn trying_the_setting_does_nothing_yet() {
    let mut h = Harness::new("|");
    h.keys("M-x").type_text("set-enable-plugins").keys("Enter").type_text("on").keys("C-n");
    assert!(h.editor.settings().enable_plugins, "試しに見せている");
    assert_eq!(orders(&mut h).len(), 0);
    h.keys("Enter");
    assert_eq!(orders(&mut h).len(), 1);
}

#[test]
fn a_command_works_like_a_built_in_one() {
    let mut h = harness("a ¦bc| d");
    h.keys("M-x").type_text("shout").keys("Enter");
    let asked = asked(&mut h);
    let input = &asked.1;
    assert_eq!((input.command.as_str(), input.cursor, input.selection.clone()), ("shout", 4, Some(2..4)));
    assert_eq!((input.file_name.as_deref(), input.language.as_str()), (Some("test.txt"), "Text"));
    say(&mut h, asked, r#"{"edits":[{"text":"BC!"}],"message":"done"}"#);
    assert_eq!((h.state().as_str(), h.message()), ("a BC!| d", "[shout] done"));
    h.keys("C-/");
    assert_eq!(h.text(), "a bc d");
}

#[test]
fn a_message_leaves_the_selection() {
    let mut h = harness("a ¦bc| d");
    h.command("shout");
    let asked = asked(&mut h);
    say(&mut h, asked, r#"{"message":"2 letters"}"#);
    assert_eq!((h.state().as_str(), h.message()), ("a ¦bc| d", "[shout] 2 letters"));
}

#[test]
fn a_plugin_may_select_what_it_wrote() {
    let mut h = harness("a| b");
    h.command("shout");
    let asked = asked(&mut h);
    say(&mut h, asked, r#"{"edits":[{"text":"XYZ"}],"cursor":4,"mark":1}"#);
    assert_eq!(h.state(), "a¦XYZ| b");
}

#[test]
fn a_failure_is_told_and_changes_nothing() {
    let mut h = harness("a| b");
    h.command("shout");
    let (request, _) = asked(&mut h);
    answer(&mut h, request, Err("It crashed".into()));
    assert_eq!((h.state().as_str(), h.message()), ("a| b", "[shout] It crashed"));
    h.command("shout");
    let (request, _) = asked(&mut h);
    h.answer_to(request, Reply::Ended(Err("Something went wrong".into())), true);
    assert_eq!(h.message(), "[shout] Something went wrong");
}

#[test]
fn a_read_only_buffer_is_refused_before_and_after() {
    let mut h = harness("a| b");
    h.keys("C-x C-q").command("shout");
    assert_eq!(h.message(), "Buffer is read-only");
    assert_eq!(orders(&mut h).len(), 0);
    h.keys("C-x C-q").command("shout");
    let asked = asked(&mut h);
    h.keys("C-x C-q");
    say(&mut h, asked, r#"{"edits":[{"text":"X"}]}"#);
    assert_eq!((h.state().as_str(), h.message()), ("a| b", "[shout] Buffer is read-only"));
}

/// 待つ間に打った文字も、動いた先のカーソルも、そのまま。
#[test]
fn what_the_user_did_meanwhile_is_kept() {
    let mut h = harness("|one two");
    h.command("shout");
    let first = asked(&mut h);
    h.type_text("zero ");
    say(&mut h, first, r#"{"edits":[{"start":4,"end":7,"text":"TWO"}],"cursor":0}"#);
    assert_eq!(h.state(), "zero |one TWO");
    h.command("shout");
    let second = asked(&mut h);
    h.keys("C-e");
    say(&mut h, second, r#"{"edits":[{"start":0,"end":4,"text":"0"}],"cursor":0}"#);
    assert_eq!(h.state(), "0 one TWO|");
}

/// 同じ所をその間に書き換えていたら、どちらを残すかは決められないので、使う人の方を残す。
#[test]
fn what_the_user_changed_meanwhile_is_not_overwritten() {
    let mut h = harness("on|e two");
    h.command("shout");
    let first = asked(&mut h);
    h.type_text("!");
    say(&mut h, first, r#"{"edits":[{"start":0,"end":3,"text":"ONE"},{"start":4,"end":7,"text":"TWO"}]}"#);
    assert_eq!(h.state(), "on!|e two", "一部だけを加えることもしない");
    assert!(h.message().starts_with("[shout] "), "{}", h.message());
}

#[test]
fn several_edits_are_undone_at_once() {
    let mut h = harness("|one two");
    h.command("shout");
    let first = asked(&mut h);
    say(&mut h, first, r#"{"edits":[{"start":0,"end":3,"text":"1"},{"start":4,"end":7,"text":"2"}]}"#);
    assert_eq!(h.text(), "1 2");
    h.keys("C-/");
    assert_eq!(h.text(), "one two");
}

#[test]
fn a_huge_buffer_is_not_handed_over() {
    let mut h = harness("|");
    h.open("big.txt", &format!("|{}", "0123456789abcde\n".repeat(MAX_INPUT_BYTES / 16)));
    h.type_text("x").command("shout");
    assert_eq!(h.message(), "A plugin takes up to 16 MB of text");
    assert!(orders(&mut h).is_empty());
}

/// 動いている間に読み直しても、動いているものは終わりまで動き、答えも使う。
#[test]
fn reloading_leaves_the_running_plugin() {
    let mut h = harness("|a");
    h.command("shout");
    let first = asked(&mut h);
    h.command("reload-plugins");
    load(&mut h, Vec::new());
    assert!(names(&h).is_empty());
    say(&mut h, first, r#"{"edits":[{"text":"X"}]}"#);
    assert_eq!(h.text(), "Xa");
}

#[test]
fn c_g_stops_a_running_plugin() {
    let mut h = harness("|a");
    h.command("shout");
    let (request, input) = asked(&mut h);
    h.elapse();
    assert_eq!(h.message(), "Running shout… 1s (C-g to cancel)");
    h.keys("C-g");
    assert_eq!(h.message(), "Canceled");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == request)));
    say(&mut h, (request, input), r#"{"edits":[{"text":"X"}]}"#);
    assert_eq!(h.text(), "a", "やめた後の返事は使わない");
}

#[test]
fn the_note_about_waiting_goes_away() {
    let mut h = harness("|a");
    h.command("shout");
    let asked = asked(&mut h);
    h.elapse();
    say(&mut h, asked, "{}");
    assert_eq!(h.message(), "");
}

#[test]
fn killing_the_buffer_stops_its_plugin() {
    let mut h = harness("|a");
    h.command("shout");
    let (request, _) = asked(&mut h);
    h.keys("C-x k Enter");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == request)));
    for _ in 0..2 {
        h.elapse();
        assert_eq!(h.message(), "", "消えたものの秒数を数え続けない");
    }
    h.open("two.txt", "|b");
    h.keys("C-x (").type_text("c").keys("C-x ) C-x e");
    assert_eq!(h.text(), "ccb", "マクロが、消えたものを待ち続けない");
}

/// ほかに待っているものがあれば、その知らせは続く。
#[test]
fn killing_the_buffer_leaves_other_waits() {
    let mut h = harness("|a");
    h.open("two.txt", "¦b|");
    h.command("translate-region").command("shout");
    h.elapse();
    h.keys("C-x k Enter");
    // 閉じても、翻訳は終わらない
    h.keys("C-a");
    h.elapse();
    assert_eq!(h.message(), "Translating… 2s (C-g to cancel)");
    h.keys("C-g");
    h.elapse();
    assert_eq!(h.message(), "Canceled");
}

/// 次の 1 打が、変わる前の本文に入らない。終われば 1 回の undo で戻る。
#[test]
fn a_macro_waits_for_the_plugin() {
    let mut h = harness("|a b c");
    h.keys("C-x ( M-x").type_text("shout").keys("Enter");
    let first = asked(&mut h);
    say(&mut h, first, r#"{"edits":[{"text":"X"}]}"#);
    h.type_text("-").keys("C-x )");
    assert_eq!(h.state(), "X-|a b c");
    h.keys("C-u 2 C-x e");
    for text in ["X-X|a b c", "X-X-X|a b c"] {
        assert!(h.editor.is_waiting());
        let next = asked(&mut h);
        let before = h.text();
        assert_eq!(next.1.text.to_string(), before);
        say(&mut h, next, r#"{"edits":[{"text":"X"}]}"#);
        assert!(h.text().starts_with(text.split('|').next().expect("head")), "{}", h.text());
    }
    assert!(!h.editor.is_waiting());
    assert_eq!(h.state(), "X-X-X-|a b c");
    h.keys("C-/");
    assert_eq!(h.text(), "X-a b c");
}

#[test]
fn c_g_leaves_what_the_macro_did_as_one_step() {
    let mut h = harness("|a");
    h.keys("C-x (").type_text("-").keys("M-x").type_text("shout").keys("Enter C-x )");
    let first = asked(&mut h);
    say(&mut h, first, r#"{"edits":[{"text":"X"}]}"#);
    h.keys("C-u 3 C-x e");
    let next = asked(&mut h);
    say(&mut h, next, r#"{"edits":[{"text":"X"}]}"#);
    assert_eq!(h.text(), "-X-X-a");
    h.editor.stop_waiting();
    h.settle();
    h.keys("C-/");
    assert_eq!(h.text(), "-Xa");
}

#[test]
fn a_failure_or_c_g_ends_the_macro() {
    for quits in [false, true] {
        let mut h = harness("|a");
        h.keys("C-x ( M-x").type_text("shout").keys("Enter").type_text("-").keys("C-x )");
        let first = asked(&mut h);
        say(&mut h, first, "{}");
        h.keys("C-u 3 C-x e");
        let (request, _) = asked(&mut h);
        if quits {
            h.editor.stop_waiting();
            h.settle();
        } else {
            answer(&mut h, request, Err("no".into()));
        }
        assert_eq!((h.text().as_str(), h.editor.is_waiting()), ("-a", false));
        assert_eq!(orders(&mut h).len(), 0);
    }
}

#[test]
fn a_call_from_outside_tells_that_it_is_still_working() {
    let mut h = harness("|a");
    assert_eq!(h.editor.call("shout", Vec::new(), &mut h.host), Outcome::Working);
}

#[test]
fn a_command_can_be_put_on_a_key_before_it_exists() {
    let mut h = enabled("|a");
    let mut maps = editor::Keymaps::from_json(testkit::DEFAULT_KEYMAP).expect("json");
    let keys = r#"{"C-c s": "shout", "C-k": "whisper", "C-c n": "nope"}"#;
    let problems = maps.apply_user(keys, |name| h.editor.commands().get(name).is_some());
    assert!(problems.is_empty(), "{problems:?}");
    h.editor.set_keymaps(maps);
    h.keys("C-k");
    assert_eq!(h.text(), "", "まだ無い間は、元の割り当て");
    load(&mut h, vec![found("a.wasm", &["shout"])]);
    assert_eq!(h.message(), "1 plugin loaded — 1 issue: keybinds.json: unknown command(s): nope, whisper");
    h.keys("C-c s");
    assert_eq!(asked(&mut h).1.command, "shout");
    h.command("disable-plugins").type_text("b").keys("C-a C-k");
    assert_eq!(h.text(), "");
    h.keys("C-c s");
    assert_eq!(orders(&mut h).len(), 0);
}

#[test]
fn built_in_commands_and_earlier_files_win() {
    let mut h = enabled("|");
    load(&mut h, vec![found("a.wasm", &["undo", "shout"]), found("b.wasm", &["shout"])]);
    let said = "1 plugin loaded — 2 issues: a.wasm: undo: already a built-in command (skipped); \
                b.wasm: shout: another plugin already has this command (skipped)";
    assert_eq!(h.message(), said);
    h.type_text("x").command("undo");
    assert_eq!((h.text().as_str(), orders(&mut h).len()), ("", 0));
}

/// 読み直すたびにコマンドを作ると、消せずに溜まる。
#[test]
fn reloading_does_not_pile_up() {
    let mut h = harness("|");
    let before = h.editor.commands().get("shout").expect("shout");
    for description in ["one", "two"] {
        h.command("reload-plugins");
        let mut again = found("a.wasm", &["shout"]);
        if let Ok((manifest, _)) = &mut again.plugin {
            manifest.commands[0].description = description.into();
        }
        load(&mut h, vec![again]);
        assert_eq!((h.message(), names(&h)), ("1 plugin loaded", vec!["shout"]));
        let now = h.editor.commands().get("shout").expect("shout");
        assert!(std::ptr::eq(before, now));
        assert_eq!(h.editor.commands().doc(now), format!("[plugin] {description}"));
    }
}

#[test]
fn reading_again_replaces_the_reading_before() {
    let mut h = harness("|");
    h.command("reload-plugins").command("reload-plugins");
    let orders = orders(&mut h);
    let [(first, _), (second, _)] = orders[..] else { panic!("{orders:?}") };
    h.answer_to(first, Reply::Plugin(Answer::Loaded(Ok(Vec::new()))), true);
    assert_eq!(names(&h).len(), 2, "前の読み込みの返事は使わない");
    h.answer_to(second, Reply::Plugin(Answer::Loaded(Err("No such folder".into()))), true);
    assert_eq!((h.message(), names(&h).len()), ("0 plugins loaded — 1 issue: No such folder", 0));
}

#[test]
fn the_report_tells_how_each_file_went() {
    let mut h = harness("|");
    h.command("debug-plugins");
    assert_eq!(h.editor.buffer().name, "*Plugin Report*");
    assert!(h.text().contains("Reading…"), "{}", h.text());
    let broken = Found { file: "b.wat".into(), plugin: Err("expected `(`\n --> 1:2".into()) };
    load(&mut h, vec![found("a.wasm", &["shout", "undo"]), broken]);
    assert_eq!(h.editor.buffer().name, "*Plugin Report*");
    assert!(h.editor.buffer().read_only);
    let text = h.text();
    for line in [
        "[loaded] a.wasm  (Loud 1.0)",
        "    M-x shout  Do shout",
        "    M-x undo  already a built-in command (skipped)",
        "[error] b.wat",
        "    expected `(`",
        "     --> 1:2",
    ] {
        assert!(text.lines().any(|l| l == line), "{line:?} が無い:\n{text}");
    }
    assert!(text.contains("plugins"), "フォルダの場所");
}

#[test]
fn the_folder_is_shown_or_the_reason() {
    let mut h = Harness::new("|");
    h.command("open-plugins-folder");
    let Some((request, Order::Locate { dir })) = orders(&mut h).pop() else { panic!("no order") };
    assert!(dir.ends_with("plugins"));
    h.answer_to(request, Reply::Plugin(Answer::Located(Ok(dir.clone()))), true);
    let shown = |e: &Effect| match e {
        Effect::Start(request, Task::Reveal(path)) if *path == dir => Some(*request),
        _ => None,
    };
    let request = h.effects.iter().find_map(shown).expect("a request");
    h.answer_to(request, Reply::Done(Err("Cannot show it".into())), true);
    assert_eq!(h.message(), "Cannot show it");
    h.command("open-plugins-folder");
    let (request, _) = orders(&mut h).pop().expect("order");
    h.answer_to(request, Reply::Plugin(Answer::Located(Err("Not yet".into()))), true);
    assert_eq!(h.message(), "Not yet");
}

#[test]
fn the_time_limit_comes_from_the_settings() {
    let settings = Settings { enable_plugins: true, plugin_timeout: 7, ..Settings::default() };
    let mut h = Harness::with_settings(settings);
    let _ = h.send(Input::Resize { width: 80., height: 24., line_height: 1., sizes: SIZES });
    load(&mut h, vec![found("a.wasm", &["shout"])]);
    h.command("shout");
    let Some((_, Order::Run { limit, .. })) = orders(&mut h).pop() else { panic!("no order") };
    assert_eq!(limit, Duration::from_secs(7));
}

/// 上限のメモリは 1 回ごとなので、重ねて動かさない。
#[test]
fn only_one_plugin_runs_at_a_time() {
    let mut h = harness("|a");
    h.command("shout");
    let first = asked(&mut h);
    h.command("whisper");
    assert_eq!(h.message(), "shout is still running (C-g to cancel)");
    assert_eq!(orders(&mut h).len(), 0);
    say(&mut h, first, r#"{"edits":[{"text":"X"}]}"#);
    h.command("whisper");
    assert_eq!((h.text().as_str(), asked(&mut h).1.command.as_str()), ("Xa", "whisper"));
}

/// 待つのは、マクロが自分で動かしたものだけ。
#[test]
fn a_macro_does_not_wait_for_a_plugin_started_by_hand() {
    let mut h = harness("|a");
    h.keys("C-x (").type_text("-").keys("C-x )").command("shout");
    h.keys("C-x e");
    assert_eq!((h.state().as_str(), h.editor.is_waiting()), ("--|a", false));
}

/// 一覧に移るのは頼んだときだけ。読み終わるまでに別のことを始めた人の、行き先を変えない。
#[test]
fn the_report_never_takes_the_keys_later() {
    let mut h = harness("|a");
    h.command("debug-plugins").keys("C-x o").type_text("b");
    load(&mut h, vec![found("a.wasm", &["shout"])]);
    h.type_text("c");
    assert_eq!(h.state(), "bc|a");
    assert!(h.editor.buffers().any(|(_, b)| b.text().to_string().contains("[loaded] a.wasm")));
    h.command("debug-plugins").keys("C-x k Enter");
    load(&mut h, vec![found("a.wasm", &["shout"])]);
    assert!(h.editor.buffers().all(|(_, b)| b.name != "*Plugin Report*"), "閉じたものは、戻さない");
}

/// シェルを書き出すと、ただのファイルになり、していた仕事はやめになる。待ちも残らない。
#[test]
fn writing_a_shell_to_a_file_forgets_its_plugin() {
    let mut h = harness("a|");
    h.command("shell").command("shout");
    let _ = asked(&mut h);
    assert_eq!(h.editor.call("end-of-buffer", Vec::new(), &mut h.host), Outcome::Working);
    h.keys("C-x C-w").type_text("list.txt").keys("Enter y");
    assert_eq!(h.editor.buffer().name, "list.txt");
    // 何かが見えている間は、待つ知らせは出ない
    h.keys("C-a");
    assert_eq!(h.message(), "");
    h.elapse();
    assert_eq!(h.message(), "", "秒数を数え続けない");
    assert_ne!(h.editor.call("end-of-buffer", Vec::new(), &mut h.host), Outcome::Working);
    h.command("shout");
    asked(&mut h);
}
