//! 会話の始まりと終わり、相手とのやり取り。

use ::agent::{Order as Wish, Past, State};
use constants::agent::SLOW_START;

use super::answer::NO_SIGN_IN;
use super::conversation::{Conversation, Line};
use super::launch::{Launch, REFUSED};
use super::notice::Status;
use super::{ALLOW, COMPOSER_LAYER, NEW, NOT_RUNNING, PANEL, REJECT, SEND, STOP, TALK_LAYER};
use crate::command::CommandResult;
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Effect, Order, Reply, Task};
use crate::model::buffer::{Buffer, BufferId};
use crate::outside::jobs::Answer;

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
            let buffers = [shown, composer].map(|buffer| self.buffers.add_hidden(buffer));
            self.features.agent = Some(Conversation::new(self.settings().agent.clone(), buffers));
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
        self.features.agent.as_ref().is_some_and(Conversation::is_running)
    }

    pub(super) fn is_agent_busy(&self) -> bool {
        self.features.agent.as_ref().is_some_and(|a| a.talk.is_busy())
    }

    /// まだ何も話していない。
    pub(super) fn is_agent_fresh(&self) -> bool {
        self.features.agent.as_ref().is_none_or(Conversation::is_fresh)
    }

    pub(super) fn is_in_agent_panel(&self) -> bool {
        self.features.agent.as_ref().is_some_and(|a| [a.shown, a.composer].contains(&self.view().buffer))
    }

    /// サイドバーを開くと、起こすことになるか。
    pub(super) fn opening_starts_agent(&self) -> bool {
        !self.is_in_agent_panel() && self.is_agent_fresh() && !self.is_agent_running()
    }

    /// 起こして、挨拶を待つ。
    pub(super) fn start_agent(&mut self, launch: Launch) {
        let Some(shown) = self.features.agent.as_ref().map(|a| a.shown) else { return };
        let opening = self.features.agent.as_ref().map(|agent| agent.opening(&launch)).unwrap_or_default();
        let task = Task::Agent {
            connection: launch.connection.clone(),
            dir: launch.dir.clone(),
            opening: opening.clone(),
        };
        let request = self.start(task, Some(shown), |e, answer, _| e.agent_answered(answer));
        let slow = self.wait(SLOW_START, |e, answer, _| {
            let waiting =
                |a: &&mut Conversation| a.slow == Some(answer.request) && a.talk.state == State::Starting;
            if let Some(agent) = e.features.agent.as_mut().filter(waiting) {
                agent.talk.is_slow = true;
                agent.version += 1;
            }
        });
        let folder = paths::abbreviate(&launch.dir, &self.env);
        if let Some(buffer) = self.buffers.get_mut(shown) {
            buffer.folder = Some(launch.dir.clone());
        }
        if let Some(agent) = &mut self.features.agent {
            agent.begin(request, launch, folder, &opening);
            agent.slow = Some(slow);
        }
    }

    /// 前の話を捨てて、始め直すか、`past` を開く。送っていない依頼は、書く所に戻す。
    pub(super) fn renew_agent(&mut self, launch: Launch, past: Option<&Past>) {
        self.unqueue_all();
        self.end_agent();
        self.rename_added(&launch.dir);
        if let Some(agent) = &mut self.features.agent {
            agent.clear(launch.clone(), past);
        }
        self.start_agent(launch);
    }

    /// 端末でサインインしてきた。同じものを起こし直す。待たせた依頼は送らず、書く所に戻す。相手が前の話を覚えていないことがある。
    pub(super) fn start_agent_again(&mut self) -> CommandResult {
        let agent = self.features.agent.as_ref().ok_or(NOT_RUNNING)?;
        if agent.talk.state != State::SigningIn {
            return Err(NO_SIGN_IN.into());
        }
        let launch = agent.launch.clone().ok_or(NOT_RUNNING)?;
        if !self.trusts_launch(&launch) {
            return Err(REFUSED.into());
        }
        self.unqueue_all();
        self.end_agent();
        self.start_agent(launch);
        Ok(())
    }

    fn end_agent(&mut self) {
        let request = self.features.agent.as_mut().map(|agent| {
            (agent.ending, agent.news) = (None, None);
            [agent.finish(), agent.slow.take()]
        });
        request.into_iter().flatten().flatten().for_each(|request| self.cancel(request));
    }

    pub(super) fn tell_agent(&mut self, order: Wish) -> CommandResult {
        let line = self.features.agent.as_ref().ok_or(NOT_RUNNING)?.line()?;
        self.tell_on(line, order);
        Ok(())
    }

    pub(super) fn tell_on(&mut self, line: Line, order: Wish) {
        self.effects.push(Effect::Tell(line.request(), Order::Agent(order)));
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

    fn agent_answered(&mut self, answer: Answer) {
        let Some(agent) = self.features.agent.as_mut().filter(|a| a.is_of(answer.request)) else {
            return;
        };
        let mut is_held = false;
        match answer.reply {
            Reply::Agent(events) => {
                // 何か届いたなら、取り寄せは済んでいる
                agent.slow = None;
                let was_slow = std::mem::take(&mut agent.talk.is_slow);
                for event in events {
                    is_held |= agent.take(event);
                }
                // 前の話が届くたびに並べ直すと、長さの 2 乗の手間になる
                agent.version += u64::from(was_slow || !agent.talk.is_loading());
            }
            Reply::Ended(how) => {
                agent.finish();
                agent.ended(Status::Exited);
                how.err().into_iter().for_each(|reason| agent.talk.note(reason));
                self.unqueue_all();
            }
            _ => {}
        }
        if is_held {
            self.hold_back("Not sent: read the above, then send again", Status::Failed);
        }
    }

    /// 待たせた依頼を送らずに書く所へ戻し、そのわけを会話に書く。
    fn hold_back(&mut self, why: &str, how: Status) {
        if self.unqueue_all()
            && let Some(agent) = &mut self.features.agent
        {
            agent.talk.note(why);
            agent.ended(how);
            agent.version += 1;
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
            return self.hold_back("Not sent: a file could not be saved first", Status::Unsent);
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
        agent.asked(text.clone());
        self.tell_on(line, Wish::Say(text));
    }

    pub(crate) fn keep_agent(&mut self) {
        let is_told_the_same = |a: &Conversation| !a.is_running() == (a.talk.state == State::Over);
        debug_assert!(self.features.agent.as_ref().is_none_or(is_told_the_same), "動いているかが食い違う");
        self.send_queued();
        self.tell_news();
        self.show_what_can_be_done();
        self.draw_agent();
    }
}
