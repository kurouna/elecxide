//! コーディングエージェントのサイドバー。相手は、試験が演じる。

mod care;
mod changes;
mod closing;
mod compose;
mod folder;
mod limits;
mod mention;
mod mixed;
mod notice;
mod options;
mod panel;
mod past;
mod several;
mod talk;

use agent::{Answer, AnswerKind, Event, Order as Wish, Question, Rest, Speaker, ToolChange, ToolKind};
use editor::{Action, Effect, Input, Order, Reply, Request, Task, WindowFrame};
use serde_json::json;
use settings::{Setting, Settings};
use testkit::{Harness, root};

pub const TOGGLE: &str = "toggle-agent-sidebar";

/// フォルダを信頼してあるもの。
pub fn trusting() -> Harness {
    let mut settings = Settings::default();
    let setting = Setting::find("agentTrustedFolders").expect("a setting");
    setting.set(&mut settings, &json!([root()])).expect("a value");
    let mut h = Harness::with_settings(settings);
    h.open("a.rs", "one|\ntwo\n");
    h
}

/// 話せるようになった所。
pub fn ready() -> Harness {
    let mut h = trusting();
    h.command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h
}

pub fn started(h: &Harness) -> Vec<(Request, String, std::path::PathBuf)> {
    let start = |effect: &Effect| match effect {
        Effect::Start(request, Task::Agent { connection, dir, .. }) => {
            Some((*request, connection.about().to_owned(), dir.clone()))
        }
        _ => None,
    };
    h.effects.iter().filter_map(start).collect()
}

pub fn hear(h: &mut Harness, events: Vec<Event>) {
    let request = started(h).last().expect("no agent").0;
    h.answer_to(request, Reply::Agent(events), false);
}

pub fn end(h: &mut Harness, how: Result<(), String>) {
    let request = started(h).last().expect("no agent").0;
    h.answer_to(request, Reply::Ended(how), true);
}

pub fn told(h: &Harness) -> Vec<Wish> {
    let wish = |effect: &Effect| match effect {
        Effect::Tell(_, Order::Agent(wish)) => Some(wish.clone()),
        _ => None,
    };
    h.effects.iter().filter_map(wish).collect()
}

/// サイドバーのペイン。会話と、依頼を書く所の順。
pub fn panes(h: &Harness) -> Vec<WindowFrame> {
    h.frame().windows.into_iter().filter(|w| w.is_panel).collect()
}

fn text_of(h: &Harness, name: &str) -> String {
    let id = panes(h).into_iter().find(|w| w.mode_line.name.starts_with(name)).map(|w| w.id).expect(name);
    let view = h.editor.windows().view(id).expect("a view");
    h.editor.buffer_of(view.buffer).expect("a buffer").text().to_string()
}

pub fn talk(h: &Harness) -> String {
    text_of(h, "Claude")
}

/// 頭の、フォルダの行を除いた会話。
pub fn said(h: &Harness) -> String {
    let all = talk(h);
    let (folder, said) = all.split_once("\n\n").unwrap_or((&all, ""));
    assert!(folder.starts_with("Works in "), "{all}");
    let caution = said.strip_prefix("Another conversation is open").and_then(|rest| rest.split_once("\n\n"));
    caution.map_or(said, |(_, said)| said).into()
}

pub fn message(h: &Harness) -> String {
    text_of(h, "Message")
}

pub fn says(text: &str) -> Event {
    Event::Said { who: Speaker::Agent, message: None, text: text.into() }
}

pub fn finished() -> Event {
    Event::Rested(Rest::Finished)
}

pub fn asks(id: u64) -> Event {
    let answer = |id: &str, kind| Answer { id: id.into(), name: id.into(), kind };
    let answers = vec![
        answer("always", AnswerKind::AllowAlways),
        answer("once", AnswerKind::AllowOnce),
        answer("no", AnswerKind::RejectOnce),
    ];
    let tool = ToolChange {
        id: format!("t{id}"),
        title: Some("Run it".into()),
        kind: Some(ToolKind::Run),
        command: Some("cargo test".into()),
        ..ToolChange::default()
    };
    Event::Asked(Question { id, tool, answers })
}

/// 会話の中の、`text` を押す。
pub fn press(h: &mut Harness, text: &str) {
    let at = talk(h).rfind(text).unwrap_or_else(|| panic!("{text}: {}", talk(h)));
    let window = Some(panes(h)[0].id);
    let _ = h.send(Input::Press { window, action: Action::Follow(at) });
}
