//! いくつもの会話で、操作と届くものを無作為に混ぜる。壊れないことのほかに、混ざらないことを確かめる。
//!
//! 動かしすぎと、同じ会話が 2 つあることは、`Conversations::is_sound` が見張っている。

use std::collections::BTreeSet;

use agent::{Event, Later, Opening};
use editor::{Effect, Reply, Request, Task};
use proptest::prelude::*;
use testkit::{Harness, root};

use super::{TOGGLE, asks, finished, panes, says, talk, trusting};

const KEYS: &[&[&str]] = &[
    &["C-c C-n"],
    &["C-c C-n"],
    &["C-c C-b", "Enter"],
    &["C-c C-b", "Enter"],
    &["C-c C-b", "C-g"],
    &["C-c C-c"],
    &["C-c C-a"],
    &["C-c C-r"],
    &["C-c C-l"],
    &["Enter"],
    &["Enter"],
    &["Enter"],
    &["C-g"],
    &["M-p"],
    &["M-n"],
    &["C-c i"],
    &["C-x o"],
];

#[derive(Clone, Debug)]
enum Act {
    Key(usize),
    Close(bool),
    Write(usize),
    /// 動いているもののうち、`.0` 番目から届く。
    Hear(usize, usize),
    Elapse,
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        6 => (0..KEYS.len()).prop_map(Act::Key),
        1 => any::<bool>().prop_map(Act::Close),
        3 => (0..100usize).prop_map(Act::Write),
        8 => (0..6usize, 0..9usize).prop_map(|(who, what)| Act::Hear(who, what)),
        1 => Just(Act::Elapse),
    ]
}

/// 取り消されても終わってもいない相手と、その会話の番号。
fn running(h: &Harness, ended: &BTreeSet<Request>) -> Vec<(Request, String)> {
    let is_gone = |request: &Request| {
        ended.contains(request) || h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if r == request))
    };
    let id = |e: &Effect| match e {
        Effect::Start(request, Task::Agent { opening: Opening::Again { id, .. }, .. }) => {
            Some((*request, id.clone()))
        }
        Effect::Start(request, Task::Agent { .. }) => Some((*request, format!("s{}", request.0))),
        _ => None,
    };
    h.effects.iter().filter_map(id).filter(|(request, _)| !is_gone(request)).collect()
}

/// 番号が偶数なら一覧に出て、3 で割り切れるなら番号でだけ開け、ほかは開けない。過去の会話は、一覧から選んだもの。
fn later(id: &str) -> Later {
    match id.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<usize>() {
        Ok(n) if n % 2 == 1 && n % 3 == 0 => Later::ById,
        Ok(n) if n % 2 == 1 => Later::Never,
        _ => Later::Listed,
    }
}

/// 一覧の仕事には、いつも同じ 2 つを返す。
fn answer_listings(h: &mut Harness) {
    let asked = |e: &mut Effect| matches!(e, Effect::Start(_, Task::AgentPast { .. }));
    for effect in h.effects.extract_if(.., asked).collect::<Vec<_>>() {
        let Effect::Start(request, _) = effect else { continue };
        let past = |id: &str| agent::Past { id: id.into(), dir: root(), title: id.into(), updated: None };
        let found = vec![past("old-a"), past("old-b")];
        h.answer_to(request, Reply::Agent(vec![Event::Past { found, is_cut: false }]), true);
    }
}

fn perform(h: &mut Harness, act: &Act, ended: &mut BTreeSet<Request>) {
    // 本文を選んでいるときに打てば、もちろん本文に入る
    let writes_to_agent =
        |h: &Harness| panes(h).last().is_some_and(|w| w.is_active) || h.editor.prompt().is_some();
    match *act {
        Act::Key(n) => {
            for key in KEYS[n] {
                if *key != "Enter" || writes_to_agent(h) {
                    h.keys(key);
                }
            }
        }
        Act::Close(is_sure) => {
            h.command("agent-close-conversation");
            if h.editor.prompt().is_some() {
                h.keys(if is_sure { "y" } else { "n" });
            }
        }
        Act::Write(n) if writes_to_agent(h) => _ = h.type_text(&format!("m{n} ")),
        Act::Write(_) => {}
        Act::Hear(who, what) => {
            let all = running(h, ended);
            let Some((request, id)) = all.get(who % all.len().max(1)).cloned() else { return };
            let event = match what {
                0..3 => {
                    let opened =
                        Event::Opened { id: id.clone(), remembers: true, holds: None, later: later(&id) };
                    vec![opened, Event::Ready]
                }
                3 => vec![asks(1)],
                4 => vec![Event::Titled(format!("<{id}>"))],
                5 | 6 => vec![finished()],
                7 => vec![says(&format!("<{id}> "))],
                _ => {
                    ended.insert(request);
                    return h.answer_to(request, Reply::Ended(Err("crashed".into())), true);
                }
            };
            h.answer_to(request, Reply::Agent(event), false);
        }
        Act::Elapse => h.elapse(),
    }
}

proptest! {
    #[test]
    fn conversations_never_mix(acts in prop::collection::vec(act(), 0..80)) {
        let mut h = trusting();
        let file = h.editor.view().buffer;
        let text = |h: &Harness| h.editor.buffers().find(|(id, _)| *id == file).map(|(_, b)| b.text().to_string());
        let before = text(&h);
        h.command(TOGGLE);
        let mut ended = BTreeSet::new();
        for act in &acts {
            perform(&mut h, act, &mut ended);
            answer_listings(&mut h);
            let all = running(&h, &ended);
            prop_assert!(all.len() <= 4, "{all:?}");
            let ids: BTreeSet<_> = all.iter().map(|(_, id)| id).collect();
            prop_assert_eq!(ids.len(), all.len(), "同じ記録に 2 つが書く: {:?}", all);
            if panes(&h).len() == 2 {
                let shown = talk(&h);
                let said: BTreeSet<_> = shown.split('<').skip(1).filter_map(|rest| rest.split('>').next()).collect();
                prop_assert!(said.len() <= 1, "混ざった: {shown}");
            }
        }
        // 依頼のつもりで打ったものが、本文に入らない
        prop_assert_eq!(text(&h), before);
    }
}
