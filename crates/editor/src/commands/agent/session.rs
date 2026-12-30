//! 会話の始まりと終わり、相手とのやり取り。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ::agent::{Event, Order as Wish, PRESETS, Press, State, Talk};
use document::Drawings;

use super::{ALLOW, COMPOSER_LAYER, NEW, NOT_RUNNING, PANEL, REJECT, SEND, STOP, TALK_LAYER};
use crate::command::CommandResult;
use crate::commands::history::Sent;
use crate::commands::preview::looks::Looks;
use crate::editor::Editor;
use crate::event::{Effect, Order, Reply, Request, Task};
use crate::input::dispatch::Step;
use crate::model::buffer::{Buffer, BufferId};
use crate::outside::files::{OpenPlan, OpenUse, Pane, Spot};
use crate::outside::host::Host;
use crate::outside::jobs::Answer;
use crate::outside::paths;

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
    /// 今見せている会話の版と、その見た目。
    pub(super) drawn: Option<(u64, Looks)>,
    pub(super) drawing: Option<(Request, u64, Looks)>,
    pub(super) drawings: Arc<Drawings>,
}

impl Agent {
    pub fn is_of(&self, buffer: BufferId) -> bool {
        [self.shown, self.composer].contains(&buffer)
    }
}

/// 書く所で押せるもの。
type Actions = &'static [(&'static str, &'static str)];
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
                drawn: None,
                drawing: None,
                drawings: Arc::default(),
            });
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

    /// 選んでいるエージェントの名前と、起動する行。
    pub(super) fn agent_line(&self) -> Result<(String, String), String> {
        let settings = self.settings();
        let known = PRESETS.iter().find(|p| p.name.eq_ignore_ascii_case(&settings.agent));
        let own =
            settings.agents.get_key_value(&settings.agent).map(|(name, line)| (name.clone(), line.clone()));
        own.or_else(|| known.map(|p| (p.name.into(), p.line.into())))
            .ok_or_else(|| format!("No agent is called {}: choose one with M-x agent-select", settings.agent))
    }

    /// 仕事をさせるフォルダ。話し始めていれば、そのフォルダのまま。でなければ、本文のファイルのプロジェクト。
    pub(super) fn agent_dir(&self, is_new: bool) -> PathBuf {
        if let Some(agent) = self.features.agent.as_ref().filter(|_| !is_new && !self.is_agent_fresh()) {
            return agent.talk.root.clone();
        }
        let dir = self.dir_shown();
        self.projects.get(dir).map_or(dir, |project| &project.root).to_owned()
    }

    pub(super) fn trusts_agent(&self, is_new: bool) -> bool {
        let dir = self.agent_dir(is_new);
        self.settings().agent_folders.iter().any(|t| paths::same_file(t, &dir, &self.env))
    }

    /// 起こして、挨拶を待つ。話の続きなら、相手は前の話を覚えていない。
    pub(super) fn start_agent(&mut self) -> CommandResult {
        let ((name, line), dir) = (self.agent_line()?, self.agent_dir(false));
        if paths::is_network(&dir) {
            return Err("Agents do not work in network folders".into());
        }
        let is_fresh = self.is_agent_fresh();
        let Some(shown) = self.features.agent.as_ref().map(|a| a.shown) else { return Ok(()) };
        let task = Task::Agent { line, dir: dir.clone() };
        let request = self.start(task, Some(shown), |e, answer, _| e.agent_answered(answer));
        if let Some(buffer) = self.buffers.get_mut(shown) {
            buffer.folder = Some(dir.clone());
        }
        let Some(agent) = &mut self.features.agent else { return Ok(()) };
        (agent.request, agent.version) = (Some(request), agent.version + 1);
        (agent.name, agent.talk.root, agent.talk.state) = (name, dir, State::Starting);
        if !is_fresh {
            agent.talk.note("Started again. The agent does not remember what was said above.");
        }
        Ok(())
    }

    /// 前の話を捨てて、始め直す。
    pub(super) fn renew_agent(&mut self) -> CommandResult {
        self.end_agent();
        if let Some(agent) = &mut self.features.agent {
            agent.talk = Talk::default();
            agent.talk.end();
        }
        self.start_agent()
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
        let request = self.features.agent.as_ref().and_then(|a| a.request).ok_or(NOT_RUNNING)?;
        self.effects.push(Effect::Tell(request, Order::Agent(order)));
        Ok(())
    }

    /// 頼んでもやめなければ、もう 1 度で終わらせる。待たせていた依頼は、書く所に戻す。
    pub(super) fn stop_agent(&mut self) -> CommandResult {
        let agent = self.features.agent.as_mut().ok_or(NOT_RUNNING)?;
        match agent.talk.state {
            State::Working => {
                agent.talk.state = State::Stopping;
                agent.version += 1;
                self.tell_agent(Wish::Stop)?;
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

    /// 待っている、いちばん古い問いに答える。
    pub(super) fn answer_agent(&mut self, allows: bool) -> CommandResult {
        let question =
            self.features.agent.as_ref().and_then(|a| a.talk.question()).ok_or("Nothing is asked")?;
        // 今回だけの答えを先に選ぶ。これからもずっと、は押して選ぶ
        let mut answers: Vec<_> = question.answers.iter().filter(|a| a.allows == allows).collect();
        answers.sort_by_key(|a| a.is_lasting);
        let answer = answers.first().ok_or("Choose one of the answers in the conversation")?;
        self.reply_to_agent(question.id, answer.id.clone())
    }

    fn reply_to_agent(&mut self, question: u64, answer: String) -> CommandResult {
        let agent = self.features.agent.as_mut().ok_or(NOT_RUNNING)?;
        if !agent.talk.answered(question, &answer) {
            return Err("That question is over".into());
        }
        agent.version += 1;
        self.tell_agent(Wish::Answer { question, answer })
    }

    pub(in crate::commands) fn is_agent_talk(&self) -> bool {
        self.features.agent.as_ref().is_some_and(|a| a.shown == self.view().buffer)
    }

    /// 会話の中の、押せる所を押す。
    pub(in crate::commands) fn press_talk(&mut self, link: &str, host: &mut dyn Host) -> CommandResult {
        let agent = self.features.agent.as_mut().ok_or(NOT_RUNNING)?;
        agent.version += 1;
        match Press::parse(link).ok_or("Nothing to press here")? {
            Press::Answer { question, answer } => return self.reply_to_agent(question, answer),
            Press::Fold(entry) => agent.talk.fold(entry),
            Press::Unqueue(index) => _ = agent.talk.queue.remove(index),
            Press::SignIn(method) => {
                agent.talk.state = State::Starting;
                agent.talk.sign_in.clear();
                return self.tell_agent(Wish::SignIn(method));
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
            _ if agent.talk.question().is_some() => ANSWERS,
            State::Idle | State::Over => SENDS,
            _ => STOPS,
        };
        self.buffers.get_mut(agent.composer).into_iter().for_each(|buffer| buffer.actions = actions);
    }

    /// 手が空いていれば、待っている依頼を送る。保存を頼んであれば、書き終わってから。
    fn send_queued(&mut self) {
        if self.files.is_saving() {
            return;
        }
        let Some(agent) = self.features.agent.as_mut().filter(|a| a.talk.state == State::Idle) else {
            return;
        };
        let Some(text) = agent.talk.queue.pop_front() else { return };
        agent.version += 1;
        agent.talk.asked(text.clone());
        if let Err(reason) = self.tell_agent(Wish::Say(text)) {
            self.fail(reason);
        }
    }

    pub(crate) fn keep_agent(&mut self) {
        self.send_queued();
        self.show_what_can_be_done();
        self.draw_agent();
    }
}
