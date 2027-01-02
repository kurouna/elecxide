use agent::{Entry, Event, Rest, Speaker, State, Talk, ToolChange, ToolContent, ToolState};
use proptest::prelude::*;

use crate::{agent_says, question, tool};

fn said(talk: &Talk) -> Vec<String> {
    let text = |entry: &Entry| match entry {
        Entry::Said { text, .. } | Entry::Note(text) => text.clone(),
        Entry::Tool(tool) => format!("{}:{:?}", tool.id, tool.state),
        Entry::Edited(files) => format!("{files:?}"),
    };
    talk.entries().map(text).collect()
}

#[test]
fn pieces_of_one_message_are_joined() {
    let mut talk = Talk::default();
    let say = |who, message: Option<&str>, text: &str| Event::Said {
        who,
        message: message.map(Into::into),
        text: text.into(),
    };
    for event in [
        say(Speaker::Thought, None, "h"),
        say(Speaker::Thought, None, "m"),
        say(Speaker::Agent, Some("1"), "a"),
        say(Speaker::Agent, Some("1"), "b"),
        say(Speaker::Agent, Some("2"), "c"),
        Event::Tool(tool("t", ToolState::Done)),
        say(Speaker::Agent, Some("2"), "d"),
    ] {
        talk.take(event);
    }
    assert_eq!(said(&talk), ["hm", "ab", "c", "t:Done", "d"]);
}

#[test]
fn a_tool_is_changed_in_place() {
    let mut talk = Talk::default();
    let first =
        ToolChange { content: Some(vec![ToolContent::Text("a".into())]), ..tool("t", ToolState::Waiting) };
    talk.take(Event::Tool(first));
    talk.take(agent_says("x"));
    let done = ToolChange { id: "t".into(), state: Some(ToolState::Done), ..ToolChange::default() };
    talk.take(Event::Tool(done));
    assert_eq!(said(&talk), ["t:Done", "x"]);
    let Some(Entry::Tool(tool)) = talk.entries().next() else { panic!() };
    assert_eq!((&*tool.title, tool.content.len()), ("title of t", 1), "書いていない所は前のまま");
}

#[test]
fn a_question_waits_on_its_tool_until_it_is_answered() {
    let mut talk = Talk::default();
    talk.asked("go".into());
    talk.take(Event::Asked(question(1, tool("t", ToolState::Waiting))));
    talk.take(Event::Asked(question(2, tool("u", ToolState::Waiting))));
    assert_eq!(talk.questions().map(|q| q.id).next(), Some(1), "古いものから");
    assert!(!talk.answered(1, "other") && !talk.answered(9, "yes"), "無い問いや、無い答え");
    assert!(talk.answered(1, "yes") && !talk.answered(1, "yes"));
    assert_eq!(talk.questions().map(|q| q.id).next(), Some(2));
    talk.take(Event::Withdrawn(2));
    assert!(!talk.is_asking());
}

#[test]
fn nothing_is_left_waiting_when_the_work_ends() {
    for (end, state) in [(true, State::Over), (false, State::Idle)] {
        let mut talk = Talk::default();
        talk.asked("go".into());
        talk.take(Event::Asked(question(1, tool("a", ToolState::Waiting))));
        talk.take(Event::Tool(tool("b", ToolState::Running)));
        talk.take(Event::Tool(tool("c", ToolState::Done)));
        if end {
            talk.end()
        } else {
            talk.take(Event::Rested(Rest::Finished))
        }
        assert_eq!((talk.is_asking(), &talk.state), (false, &state));
        assert_eq!(said(&talk), ["go", "a:Failed", "b:Failed", "c:Done"]);
    }
}

/// やめるよう頼んだのと入れ違いに来た問いは、つなぎ役がやめたと答える。使う人には尋ねない。
#[test]
fn nothing_is_asked_while_stopping() {
    let mut talk = Talk::default();
    talk.asked("go".into());
    talk.stopping();
    talk.take(Event::Asked(question(1, tool("a", ToolState::Waiting))));
    assert_eq!((talk.is_asking(), &talk.state), (false, &State::Stopping));
    assert_eq!(said(&talk), ["go", "a:Waiting"], "何をしようとしていたかは残す");
    talk.take(Event::Rested(Rest::Stopped));
    talk.asked("again".into());
    talk.take(Event::Asked(question(2, tool("b", ToolState::Waiting))));
    assert!(talk.is_asking(), "次の依頼では、また尋ねる");
}

/// 終わった相手から遅れて届いたことで、また話せるように見せない。
#[test]
fn nothing_happens_after_the_end() {
    let mut talk = Talk::default();
    talk.asked("go".into());
    talk.end();
    let before = talk.clone();
    for event in [
        Event::Ready,
        Event::SignIn { methods: Vec::new(), reason: String::new() },
        Event::Asked(question(1, tool("a", ToolState::Waiting))),
        Event::Tool(tool("b", ToolState::Running)),
        Event::Rested(Rest::Finished),
    ] {
        talk.take(event);
        assert_eq!(talk, before);
    }
}

/// 裏で描いている間に続きが届いても、描いている方は変わらない。
#[test]
fn a_copy_does_not_change() {
    let mut talk = Talk::default();
    talk.take(agent_says("a"));
    let copy = talk.clone();
    talk.take(agent_says("b"));
    assert_eq!((said(&copy), said(&talk)), (vec!["a".to_owned()], vec!["ab".to_owned()]));
}

proptest! {
    /// 分けて届いても、つないで届いたのと同じになる。
    #[test]
    fn how_it_is_cut_does_not_matter(parts in prop::collection::vec(".{0,5}", 1..8)) {
        let (mut one, mut many) = (Talk::default(), Talk::default());
        one.take(agent_says(&parts.concat()));
        parts.iter().for_each(|part| many.take(agent_says(part)));
        prop_assert_eq!(one, many);
    }
}

fn loading() -> Talk {
    let mut talk = Talk::default();
    talk.take(Event::Failed("mine".into()));
    talk.start(true);
    talk.take(agent_says("before"));
    talk.take(Event::Asked(question(1, tool("t", ToolState::Running))));
    talk.take(Event::Plan(vec![agent::Step { text: "step".into(), state: agent::StepState::Running }]));
    talk
}

fn opened(remembers: bool) -> Event {
    Event::Opened { id: "s".into(), remembers, holds: None, later: agent::Later::Listed }
}

/// 開き終わった所までが、前の話。続かないなら、届いた分だけを捨てる。
#[test]
fn opening_ends_what_was_said_before() {
    for (remembers, left) in [(true, &["mine", "before", "t:Failed"][..]), (false, &["mine"])] {
        let mut talk = loading();
        talk.take(opened(remembers));
        assert_eq!(said(&talk), left);
        assert!(!talk.is_loading() && !talk.is_asking() && talk.plan.is_empty());
    }
    let mut talk = loading();
    talk.end();
    assert_eq!(said(&talk), ["mine"], "途中までのものを、全部だと思わせない");
}

/// サインインの後は、初めから届き直す。
#[test]
fn signing_in_while_loading_starts_over() {
    let mut talk = loading();
    talk.take(Event::SignIn { methods: Vec::new(), reason: String::new() });
    assert_eq!(said(&talk), ["mine"]);
    talk.state = State::Starting;
    assert!(talk.is_loading());
    talk.take(agent_says("before"));
    talk.take(opened(true));
    assert_eq!(said(&talk), ["mine", "before"]);
}

/// 答える前に同じ道具についてまた尋ねられても、前の問いの中身は、尋ねられたときのまま。
#[test]
fn a_second_question_does_not_rewrite_the_first() {
    let mut talk = Talk::default();
    talk.asked("go".into());
    let ask = |id, command: &str| {
        let tool = ToolChange { command: Some(command.into()), ..tool("t", ToolState::Waiting) };
        Event::Asked(question(id, tool))
    };
    talk.take(ask(1, "rm -rf build"));
    let seen = talk.clone();
    talk.take(ask(2, "ls"));
    let asked: Vec<_> = talk
        .entries()
        .filter_map(|entry| match entry {
            Entry::Tool(tool) => {
                Some((tool.command.clone()?, tool.questions.iter().map(|q| q.id).collect::<Vec<_>>()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(asked, [("rm -rf build".to_owned(), vec![1]), ("ls".to_owned(), vec![2])]);
    assert!(talk.asks_as_in(&seen, 1) && !talk.asks_as_in(&seen, 2));
    assert!(talk.answered(1, "yes") && talk.answered(2, "yes") && !talk.is_asking());
    // 済んだことは、後の項目にだけ届く
    talk.take(Event::Tool(tool("t", ToolState::Done)));
    talk.take(Event::Rested(Rest::Finished));
    assert_eq!(said(&talk), ["go", "t:Done", "t:Done"]);
}

/// 過去の会話を開く前のサインインに失敗しても、わけが残る。
#[test]
fn why_a_sign_in_failed_is_kept_while_a_past_talk_is_opened() {
    let mut talk = Talk::default();
    talk.start(true);
    talk.take(Event::SignIn { methods: Vec::new(), reason: "the key was refused".into() });
    assert_eq!((talk.state, &*talk.sign_in_reason), (State::SigningIn, "the key was refused"));
}

/// 起こし直した相手は、番号を初めから付けるかもしれない。前の相手の道具を書き替えない。
#[test]
fn numbers_of_a_former_agent_are_not_taken_over() {
    let mut talk = Talk::default();
    talk.start(false);
    talk.take(Event::Ready);
    talk.asked("one".into());
    talk.take(Event::Tool(tool("1", ToolState::Done)));
    talk.end();
    talk.start(false);
    talk.take(Event::Ready);
    talk.asked("two".into());
    talk.take(Event::Asked(question(1, tool("1", ToolState::Waiting))));
    assert_eq!(said(&talk), ["one", "1:Done", "two", "1:Waiting"]);
    talk.end();
    assert_eq!(said(&talk), ["one", "1:Done", "two", "1:Failed"]);
}
