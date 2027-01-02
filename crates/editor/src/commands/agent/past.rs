//! 過去の会話を選び、続きから話す。
//!
//! コマンドは 2 つ。信頼を確かめるものと、一覧を頼んで選ばせるもの。1 つにすると、信頼の答えを覚える前に、一覧の仕事が始まる。

use std::collections::HashSet;

use ::agent::{Event, Past, one_line, sign_in_line};
use constants::agent::{PAST_MAX, SLOW_START};
use transform::{DateTime, format_datetime};

use super::choose::labelled;
use super::intake::title_of;
use super::launch::{FOLDER, Launch, REFUSED, TRUST, ask_about, subject, trusted};
use super::{OPEN_PAST, PANEL, RESUME};
use crate::command::{Accepts, ArgSpec, Ask, CommandResult, CommandSpec, Context, Picker, Source};
use crate::commands::{INTERNAL, WINDOWS};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Reply, Request, Task};
use crate::model::listing::Target;
use crate::outside::host::Host;
use crate::outside::jobs::Answer;

const GONE: &str = "That conversation is not listed any more";

/// 前に尋ねた、過去の会話。
#[derive(Debug, Default)]
pub(in crate::commands) struct PastTalks {
    /// 尋ねる相手とフォルダ。
    launch: Option<Launch>,
    /// 新しいものが先。
    found: Vec<Listed>,
    /// 並べていないものがある。
    is_cut: bool,
    /// 一覧を頼んだ仕事と、取り寄せているかもしれないと伝える時計。
    asked: Option<(Request, Request)>,
}

#[derive(Debug)]
struct Listed {
    past: Past,
    at: Option<DateTime>,
    /// 選ぶときに見せる、日時と題。
    label: String,
}

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(RESUME, "Go on with a past conversation; C-u asks for the folder", WINDOWS, |c| {
        if c.prefix.is_some() {
            let dir = c.arg(1).to_owned();
            return ask_about(c, &dir);
        }
        let launch = trusted(c)?;
        c.editor.features.agent_past = PastTalks { launch: Some(launch.clone()), ..PastTalks::default() };
        let spec = c.editor.commands().get(OPEN_PAST).ok_or(GONE)?;
        c.editor.go_on(Some(Target::own(launch)), spec, None, Vec::new(), c.host);
        Ok(())
    })
    .subject(|e| subject(e, RESUME))
    .args(&[TRUST, FOLDER]),
    CommandSpec::new(OPEN_PAST, "Open this past conversation with the coding agent", INTERNAL, open).args(&[
        ArgSpec::new(
            Source::Pick(&Picker {
                history: "",
                candidates: |ask, typed| {
                    let all = &ask.editor.features.agent_past.found;
                    labelled(all.iter().map(|one| (&*one.past.id, one.label.clone())), typed)
                },
                accepts: Accepts::Selected,
                select: |_, _, all| (!all.is_empty()).then_some(0),
            }),
            |ask| {
                let dir = about(ask).map(|launch| paths::abbreviate(&launch.dir, &ask.editor.env));
                format!("Past conversation in {}: ", ::agent::visible(&dir.unwrap_or_default()))
            },
        )
        .prepare(Editor::ask_for_past)
        .waiting(|ask| format!("[Asking {}]", name(ask))),
    ]),
];

fn about<'a>(ask: &Ask<'a>) -> Option<&'a Launch> {
    ask.subject?.get()
}

fn name<'a>(ask: &Ask<'a>) -> &'a str {
    about(ask).map_or("the agent", |launch| &launch.name)
}

fn open(c: &mut Context<'_>) -> CommandResult {
    let launch = c.subject.as_ref().and_then(Target::get::<Launch>).ok_or(GONE)?.clone();
    if !c.editor.trusts_launch(&launch) {
        return Err(REFUSED.into());
    }
    let all = &c.editor.features.agent_past.found;
    let past = all.iter().find(|one| one.past.id == c.arg(0)).ok_or(GONE)?.past.clone();
    let open = c.editor.features.agent.iter().find(|agent| agent.is_about(&past.id, &launch));
    let open = open.map(|agent| (agent.shown, agent.is_half_read()));
    open.into_iter().for_each(|(id, _)| c.editor.show_conversation(id));
    c.editor.open_panel(&PANEL);
    match open {
        Some((_, false)) => Ok(()),
        // 読み込みの途中で落ちたものは、その場で読み直す
        _ => c.editor.open_conversation(launch, Some(&past)),
    }
}

impl Editor {
    fn ask_for_past(&mut self) -> Option<Request> {
        let Launch { connection, dir, .. } = self.features.agent_past.launch.clone()?;
        let task = Task::AgentPast { connection, dir };
        let request = self.start(task, None, |e, answer, host| e.past_found(answer, host));
        // 閉じたか、尋ね直したか、何か届いたら、要らない
        let is_waiting = |e: &Self, slow| {
            e.features.agent_past.asked.is_some_and(|asked| asked.1 == slow && e.is_still_waiting(asked.0))
        };
        let slow = self.wait_while(is_waiting, SLOW_START, |e, _, _| {
            let PastTalks { launch, asked, .. } = &e.features.agent_past;
            if let Some(((request, _), launch)) = asked.zip(launch.as_ref()) {
                let why = "the first start may take a while to download the agent, C-g to cancel";
                let words = format!("[Asking {}: {why}]", launch.name);
                e.still_waiting(request, words);
            }
        });
        self.features.agent_past.asked = Some((request, slow));
        Some(request)
    }

    fn past_found(&mut self, answer: Answer, host: &mut dyn Host) {
        let mut failure = None;
        // 何か届いたなら、取り寄せは済んでいる
        self.features.agent_past.asked = None;
        match answer.reply {
            Reply::Agent(events) => {
                for event in events {
                    match event {
                        Event::Past { found, is_cut } => {
                            self.features.agent_past.is_cut |= is_cut;
                            self.add_past(found, host);
                        }
                        Event::SignIn { reason, .. } => {
                            self.abort_minibuffer();
                            return self.sign_in_for_past(&reason);
                        }
                        _ => {}
                    }
                }
            }
            Reply::Ended(how) => failure = how.err(),
            _ => return,
        }
        let PastTalks { found, is_cut, .. } = &self.features.agent_past;
        let (count, is_cut) = (found.len(), *is_cut || failure.is_some());
        if let Some(why) = failure.filter(|_| count == 0) {
            self.abort_minibuffer();
            return self.echo(one_line(&why));
        }
        let notice = match count {
            0 if !answer.is_last => return,
            0 if is_cut => Some("[Too many conversations to look through]".into()),
            0 => Some("[No past conversations in this folder]".into()),
            _ => is_cut.then(|| format!("[first {count} conversations]")),
        };
        self.candidates_came(answer.request, notice);
        if count >= PAST_MAX {
            self.cancel(answer.request);
        }
    }

    /// 尋ねたフォルダのものだけを、新しい順に並べる。
    fn add_past(&mut self, found: Vec<Past>, host: &dyn Host) {
        let PastTalks { launch, found: all, is_cut, .. } = &mut self.features.agent_past;
        let Some(launch) = launch else { return };
        let mut known: HashSet<String> = all.iter().map(|one| one.past.id.clone()).collect();
        for past in found {
            if !paths::same_file(&past.dir, &launch.dir, &self.env) || !known.insert(past.id.clone()) {
                continue;
            }
            let at = past.updated.as_deref().and_then(|time| host.local_time(time));
            let time = at.map(|at| format_datetime(&at, "YYYY-MM-DD HH:mm  ")).unwrap_or_default();
            let title = Some(title_of(&past.title)).filter(|title| !title.is_empty());
            let label = format!("{time}{}", title.as_deref().unwrap_or("(no title)"));
            all.push(Listed { past, at, label });
        }
        all.sort_by_key(|one| std::cmp::Reverse(one.at));
        *is_cut |= all.len() >= PAST_MAX;
        all.truncate(PAST_MAX);
    }

    /// 一覧を見るのにサインインが要る。会話を起こせば、サイドバーがその方法を見せる。
    fn sign_in_for_past(&mut self, reason: &str) {
        let Some(launch) = self.features.agent_past.launch.clone() else { return };
        self.open_panel(&PANEL);
        if self.is_agent_fresh() && !self.is_agent_running() {
            let opened = self.open_conversation(launch, None);
            return opened.err().into_iter().for_each(|why| self.echo(why));
        }
        // 今の会話は残すので、方法はここで伝える
        let how = sign_in_line(&launch.connection).map(|line| format!("run `{line}` in a terminal"));
        self.echo(format!("Sign in to see past conversations: {}", how.unwrap_or_else(|| one_line(reason))));
    }
}
