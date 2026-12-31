//! 会話の始まりと終わり、相手とのやり取り。

use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use ::agent::{AnswerKind, Event, Order as Wish, Press, State, Talk, question_name};
use document::Drawings;

use super::launch::Launch;
use super::{ALLOW, COMPOSER_LAYER, NEW, NOT_RUNNING, PANEL, REJECT, SEND, STOP, TALK_LAYER};
use crate::command::CommandResult;
use crate::commands::history::Sent;
use crate::commands::preview::looks::Looks;
use crate::display::{self, Rows};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Effect, Order, Reply, Request, Task};
use crate::input::dispatch::Step;
use crate::model::buffer::{Buffer, BufferId};
use crate::model::listing::Spot;
use crate::model::view::View;
use crate::outside::files::{OpenPlan, OpenUse, Pane};
use crate::outside::host::Host;
use crate::outside::jobs::Answer;

/// サイドバーに出すエージェントとの会話。1 度に 1 つ。
#[derive(Debug)]
pub(in crate::commands) struct Agent {
    /// 会話を見せるバッファと、依頼を書くバッファ。
    pub(super) shown: BufferId,
    pub(super) composer: BufferId,
    pub(super) name: String,
    pub(super) talk: Talk,
    /// `talk` が変わるたびに増える。
    pub(super) version: u64,
    /// 動いていなければ `None`。
    request: Option<Request>,
    pub(super) sent: Sent,
    /// 保存してから送る、待たせている依頼の番号と、保存を頼んだときの、書けなかった保存の数。
    pub(super) saves: Vec<(u64, u64)>,
    /// 今見せている会話の版と、その見た目。
    pub(super) drawn: Option<(u64, Looks)>,
    pub(super) drawing: Option<Drawing>,
    /// 今見せている会話。
    pub(super) seen: Talk,
    /// キーで答えようとして、始まりから見せた問いと、そのときの会話。1 画面に収まらない問いは、始まりを見せてからでないと答えられない。
    read: Option<(u64, Talk)>,
    pub(super) drawings: Arc<Drawings>,
}

/// 裏で並べている会話。
#[derive(Debug)]
pub(super) struct Drawing {
    pub version: u64,
    pub looks: Looks,
    pub talk: Talk,
}

/// 話の通じる相手。会話を書き換える前に手に入れる。書き換えた後に、伝えられないと分かることが無い。
#[derive(Clone, Copy)]
struct Line(Request);

impl Agent {
    fn line(&self) -> Result<Line, String> {
        self.request.map(Line).ok_or_else(|| NOT_RUNNING.into())
    }

    pub fn is_of(&self, buffer: BufferId) -> bool {
        [self.shown, self.composer].contains(&buffer)
    }
}

/// 書く所で押せるもの。
type Actions = &'static [(&'static str, &'static str)];
const CRAMPED: &str = "Widen the sidebar to read what is asked";
const SENDS: Actions = &[(SEND, "send")];
const STOPS: Actions = &[(STOP, "stop")];
const ANSWERS: Actions = &[(ALLOW, "allow"), (REJECT, "deny")];

impl Editor {
    /// サイドバーに並べるバッファ。まだ無ければ作る。
    pub(super) fn agent_panes(&mut self) -> Vec<(BufferId, f32)> {
        if self.features.agent.is_none() {
            let ending = self.env.line_ending;
            let mut shown = Buffer::sidebar(PANEL.title, TALK_LAYER, true, ending);
            shown.actions = &[(NEW, "new")];
            let mut composer = Buffer::sidebar("Message", COMPOSER_LAYER, false, ending);
            composer.actions = SENDS;
            let mut talk = Talk::default();
            talk.end();
            self.features.agent = Some(Agent {
                shown: self.buffers.add_hidden(shown),
                composer: self.buffers.add_hidden(composer),
                name: self.settings().agent.clone(),
                talk,
                version: 0,
                request: None,
                sent: Sent::default(),
                saves: Vec::new(),
                drawn: None,
                drawing: None,
                seen: Talk::default(),
                read: None,
                drawings: Arc::default(),
            });
        }
        if let Some(agent) = self.features.agent.as_ref().filter(|a| a.talk.is_asking())
            && let Some(buffer) = self.buffers.get_mut(agent.shown)
        {
            // 隠している間に尋ねられた
            buffer.last_point = buffer.text().len();
        }
        let share = constants::agent::COMPOSER_SHARE;
        self.features.agent.iter().flat_map(|a| [(a.shown, 1. - share), (a.composer, share)]).collect()
    }

    pub(super) fn is_agent_running(&self) -> bool {
        self.features.agent.as_ref().is_some_and(|a| a.request.is_some())
    }

    pub(super) fn is_agent_busy(&self) -> bool {
        self.features.agent.as_ref().is_some_and(|a| a.talk.is_busy())
    }

    /// まだ何も話していない。
    pub(super) fn is_agent_fresh(&self) -> bool {
        self.features.agent.as_ref().is_none_or(|a| a.talk.entries().next().is_none())
    }

    pub(super) fn is_in_agent_panel(&self) -> bool {
        self.features.agent.as_ref().is_some_and(|a| a.is_of(self.view().buffer))
    }

    /// サイドバーを開くと、起こすことになるか。
    pub(super) fn opening_starts_agent(&self) -> bool {
        !self.is_in_agent_panel() && self.is_agent_fresh() && !self.is_agent_running()
    }

    /// 起こして、挨拶を待つ。話の続きなら、相手は前の話を覚えていない。
    pub(super) fn start_agent(&mut self, launch: Launch) {
        let Launch { name, connection, dir } = launch;
        let is_fresh = self.is_agent_fresh();
        let Some(shown) = self.features.agent.as_ref().map(|a| a.shown) else { return };
        let task = Task::Agent { connection, dir: dir.clone() };
        let request = self.start(task, Some(shown), |e, answer, _| e.agent_answered(answer));
        if let Some(buffer) = self.buffers.get_mut(shown) {
            buffer.folder = Some(dir.clone());
        }
        let Some(agent) = &mut self.features.agent else { return };
        (agent.request, agent.version) = (Some(request), agent.version + 1);
        (agent.name, agent.talk.root, agent.talk.state) = (name, dir, State::Starting);
        if !is_fresh {
            agent.talk.note("Started again. The agent does not remember what was said above.");
        }
    }

    /// 前の話を捨てて、始め直す。送っていない依頼は、書く所に戻す。
    pub(super) fn renew_agent(&mut self, launch: Launch) {
        self.unqueue_all();
        self.end_agent();
        if let Some(agent) = &mut self.features.agent {
            agent.talk = Talk::default();
            agent.talk.end();
        }
        self.start_agent(launch);
    }

    fn end_agent(&mut self) {
        let request = self.features.agent.as_mut().and_then(|agent| {
            agent.version += 1;
            agent.talk.end();
            agent.request.take()
        });
        request.into_iter().for_each(|request| self.cancel(request));
    }

    pub(super) fn tell_agent(&mut self, order: Wish) -> CommandResult {
        let line = self.features.agent.as_ref().ok_or(NOT_RUNNING)?.line()?;
        self.tell_on(line, order);
        Ok(())
    }

    fn tell_on(&mut self, Line(request): Line, order: Wish) {
        self.effects.push(Effect::Tell(request, Order::Agent(order)));
    }

    /// 頼んでもやめなければ、もう 1 度で終わらせる。待たせていた依頼は、書く所に戻す。
    pub(super) fn stop_agent(&mut self) -> CommandResult {
        let agent = self.features.agent.as_mut().ok_or(NOT_RUNNING)?;
        match agent.talk.state {
            State::Working => {
                let line = agent.line()?;
                agent.talk.stopping();
                agent.version += 1;
                self.tell_on(line, Wish::Stop);
            }
            State::Stopping | State::Starting | State::SigningIn => {
                self.end_agent();
                self.echo("Ended the agent");
            }
            State::Idle | State::Over => return Err("The agent is not doing anything".into()),
        }
        self.unqueue_all();
        Ok(())
    }

    /// 見えている問いの、いちばん上のものに、キーで答える。見えていなければ答えず、まず見せる。
    pub(super) fn answer_agent(&mut self, kind: AnswerKind, host: &mut dyn Host) -> CommandResult {
        let agent = self.features.agent.as_ref().ok_or(NOT_RUNNING)?;
        let (shown, all): (_, Vec<_>) = (agent.shown, agent.talk.questions().cloned().collect());
        let first = all.first().ok_or("Nothing is asked")?;
        if self.is_agent_cramped(host) {
            return Err(CRAMPED.into());
        }
        let Some(question) = all.iter().find(|q| self.shows_question(q.id, host)) else {
            self.open_panel(&PANEL);
            let id = first.id;
            match self.place_of_question(id) {
                Some(at) => {
                    let text = self.buffers[shown].text();
                    let lines = text.line_of(at.start)..text.line_of(at.end) + 1;
                    for window in self.windows.place_cursors(shown, &self.buffers[shown], at.start) {
                        self.with_rows(window, host, |rows, view| {
                            display::reveal_lines(rows, view, lines.clone());
                        });
                    }
                    if let Some(agent) = &mut self.features.agent {
                        agent.read = Some((id, agent.seen.clone()));
                    }
                }
                None => self.show_end_of_talk(),
            }
            return Err("Read what is asked, then answer again".into());
        };
        // これからもずっと、の答えは、押して選ぶ
        let answer = question.answers.iter().find(|a| a.kind == kind);
        let answer = answer.ok_or("Choose one of the answers in the conversation")?;
        self.reply_to_agent(question.id, answer.id.clone(), host)?;
        self.show_end_of_talk();
        Ok(())
    }

    /// 並べてある会話の中の、何を尋ねているかの始まりから、最後の答えまで。まだ並べていなければ `None`。
    fn place_of_question(&self, id: u64) -> Option<Range<usize>> {
        let buffer = &self.buffers[self.features.agent.as_ref()?.shown];
        let (form, name) = (buffer.form()?, question_name(id));
        let (_, line) = form.anchors.iter().find(|(anchor, _)| *anchor == name)?;
        let is_of =
            |link: &str| matches!(Press::parse(link), Some(Press::Answer { question, .. }) if question == id);
        let (last, _) = form.links.iter().rfind(|(_, link)| is_of(link))?;
        Some(buffer.text().line_start(*line)..last.start)
    }

    /// 出ているが、折り返せないほど狭い。右が切れて、読めない。
    fn is_agent_cramped(&mut self, host: &dyn Host) -> bool {
        let window = self.features.agent.as_ref().and_then(|a| self.features.panels.pane_of(a.shown));
        window.is_some_and(|window| self.with_rows(window, host, |rows, _| rows.is_wrapping()) == Some(false))
    }

    /// 使う人に、その問いが、今のとおりに見えているか。長い問いは、始まりを見せた後に、答えの所が見えていればよい。
    fn shows_question(&mut self, id: u64, host: &dyn Host) -> bool {
        let agent = self.features.agent.as_ref().filter(|a| a.talk.asks_as_in(&a.seen, id));
        let is_read = agent
            .and_then(|a| a.read.as_ref().map(|(read, talk)| *read == id && a.talk.asks_as_in(talk, id)))
            .unwrap_or(false);
        let window = agent.and_then(|a| self.features.panels.pane_of(a.shown));
        let Some((window, at)) = window.zip(self.place_of_question(id)) else { return false };
        let shows = |rows: &Rows<'_>, view: &mut View| {
            let shows = |at| display::is_visible(rows, view, at);
            shows(at.end) && (is_read || shows(at.start))
        };
        self.with_rows(window, host, shows) == Some(true)
    }

    fn reply_to_agent(&mut self, question: u64, answer: String, host: &dyn Host) -> CommandResult {
        if self.is_agent_cramped(host) {
            return Err(CRAMPED.into());
        }
        let agent = self.features.agent.as_mut().ok_or(NOT_RUNNING)?;
        let is_asked = agent.talk.questions().any(|q| q.id == question);
        if is_asked && !agent.talk.asks_as_in(&agent.seen, question) {
            return Err("What is asked has just changed: read it, then answer again".into());
        }
        let line = agent.line()?;
        if !agent.talk.answered(question, &answer) {
            return Err("That question is over".into());
        }
        agent.version += 1;
        self.tell_on(line, Wish::Answer { question, answer });
        Ok(())
    }

    pub(in crate::commands) fn is_agent_talk(&self) -> bool {
        self.features.agent.as_ref().is_some_and(|a| a.shown == self.view().buffer)
    }

    /// 会話の中の、押せる所を押す。
    pub(in crate::commands) fn press_talk(&mut self, link: &str, host: &mut dyn Host) -> CommandResult {
        let agent = self.features.agent.as_mut().ok_or(NOT_RUNNING)?;
        match Press::parse(link).ok_or("Nothing to press here")? {
            Press::Answer { question, answer } => return self.reply_to_agent(question, answer, host),
            Press::Fold(entry) => {
                agent.talk.fold(entry);
                agent.version += 1;
            }
            Press::Unqueue(id) => {
                let text = agent.talk.unqueue(id).ok_or("Already sent")?;
                agent.saves.retain(|(waiting, _)| *waiting != id);
                agent.version += 1;
                self.give_back(vec![text]);
            }
            Press::SignIn(method) => {
                if agent.talk.state != State::SigningIn {
                    return Err("The agent does not wait for a sign-in any more".into());
                }
                let line = agent.line()?;
                agent.talk.state = State::Starting;
                agent.talk.sign_in.clear();
                agent.version += 1;
                self.tell_on(line, Wish::SignIn(method));
            }
            Press::Open { path, line } => return self.open_from_talk(&path, line),
            Press::Link(to) => {
                let form = self.buffer().form().cloned().ok_or("Nothing to press here")?;
                return self.open_link(&to, &form, host);
            }
        }
        Ok(())
    }

    fn open_from_talk(&mut self, path: &Path, line: Option<usize>) -> CommandResult {
        let root = self.buffer().dir().unwrap_or(&self.env.current_dir);
        let path = if path.is_absolute() { path.to_owned() } else { paths::join(root, path) };
        // 押しただけで、ほかの PC に名乗らせない
        if paths::is_network(&path) {
            return Err(format!("Not opened: {}", path.display()));
        }
        let spot = line.map(|line| Spot::Line(line, 0..0));
        let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot };
        self.keyboard.steps.push_back(Step::Open(OpenPlan { path, usage }));
        Ok(())
    }

    fn agent_answered(&mut self, answer: Answer) {
        let Some(agent) = self.features.agent.as_mut().filter(|a| a.request == Some(answer.request)) else {
            return;
        };
        agent.version += 1;
        let told = match answer.reply {
            Reply::Agent(events) => {
                let told = events.iter().rev().find_map(|event| match event {
                    Event::Asked(_) => Some("is asking you something"),
                    Event::SignIn(_) => Some("needs you to sign in"),
                    Event::Rested(_) => Some("has finished"),
                    _ => None,
                });
                events.into_iter().for_each(|event| agent.talk.take(event));
                told
            }
            Reply::Ended(how) => {
                agent.request = None;
                agent.talk.end();
                how.err().into_iter().for_each(|reason| agent.talk.note(reason));
                self.unqueue_all();
                Some("has ended")
            }
            _ => None,
        };
        // 見えているなら、会話を見れば分かる
        let is_shown = self.features.panels.is_shown(&PANEL);
        if let (Some(told), Some(agent), false) = (told, &self.features.agent, is_shown) {
            self.echo(format!("{} {told}", agent.name));
        }
    }

    /// 今できることを、キーと一緒に書く所の下に出す。
    fn show_what_can_be_done(&mut self) {
        let Some(agent) = &self.features.agent else { return };
        let actions = match agent.talk.state {
            _ if agent.talk.is_asking() => ANSWERS,
            State::Idle | State::Over => SENDS,
            _ => STOPS,
        };
        self.buffers.get_mut(agent.composer).into_iter().for_each(|buffer| buffer.actions = actions);
    }

    /// 手が空いていれば、待っている依頼を送る。保存を頼んであれば、書けてから。
    fn send_queued(&mut self) {
        let failures = self.files.failures;
        if self.features.agent.as_ref().is_some_and(|a| a.saves.iter().any(|(_, before)| *before != failures))
        {
            // 前の中身を見て働かせない
            if self.unqueue_all()
                && let Some(agent) = &mut self.features.agent
            {
                agent.talk.note("Not sent: a file could not be saved first");
                agent.version += 1;
            }
            return;
        }
        if self.files.is_saving() {
            return;
        }
        let Some(agent) = &mut self.features.agent else { return };
        agent.saves.clear();
        if agent.talk.state != State::Idle {
            return;
        }
        let Ok(line) = agent.line() else { return };
        let Some(text) = agent.talk.dequeue() else { return };
        agent.version += 1;
        agent.talk.asked(text.clone());
        self.tell_on(line, Wish::Say(text));
    }

    pub(crate) fn keep_agent(&mut self) {
        let is_told_the_same = |a: &Agent| (a.request.is_none()) == (a.talk.state == State::Over);
        debug_assert!(self.features.agent.as_ref().is_none_or(is_told_the_same), "動いているかが食い違う");
        self.send_queued();
        self.show_what_can_be_done();
        self.draw_agent();
    }
}
