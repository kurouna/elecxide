//! 会話の始まりと終わり、相手とのやり取り。

use ::agent::{Event, Order as Wish, State};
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

const NOT_SENT: &str = "Not sent: read the above, then send again";
const CONFUSED: &str =
    "Ended the agent: it took this for another conversation that is open. Close that one first";
const NODE: &str =
    "This agent is started with npx, which comes with Node.js: check that Node.js is installed";

impl Editor {
    /// サイドバーに並べるバッファ。まだ会話が無ければ始める。
    pub(super) fn agent_panes(&mut self) -> Vec<(BufferId, f32)> {
        if self.features.agent.current().is_none() {
            self.add_conversation();
        }
        if let Some(agent) = self.features.agent.current().filter(|a| a.talk.is_asking())
            && let Some(buffer) = self.buffers.get_mut(agent.shown)
        {
            // 見せていない間に尋ねられた
            buffer.last_point = buffer.text().len();
        }
        let share = constants::agent::COMPOSER_SHARE;
        let now = self.features.agent.current();
        now.into_iter().flat_map(|a| [(a.shown, 1. - share), (a.composer, share)]).collect()
    }

    /// 会話を見せるバッファと、依頼を書くバッファを作る。
    pub(super) fn agent_buffers(&mut self) -> [BufferId; 2] {
        let ending = self.env.line_ending;
        let mut shown = Buffer::sidebar(PANEL.title, TALK_LAYER, true, ending);
        shown.actions = &[(NEW, "new")];
        let mut composer = Buffer::sidebar("Message", COMPOSER_LAYER, false, ending);
        composer.actions = SENDS;
        [shown, composer].map(|buffer| self.buffers.add_hidden(buffer))
    }

    pub(super) fn is_agent_running(&self) -> bool {
        self.features.agent.current().is_some_and(Conversation::is_running)
    }

    /// まだ何も話していない。
    pub(super) fn is_agent_fresh(&self) -> bool {
        self.features.agent.current().is_none_or(Conversation::is_fresh)
    }

    pub(super) fn is_in_agent_panel(&self) -> bool {
        self.features.agent.current().is_some_and(|a| [a.shown, a.composer].contains(&self.view().buffer))
    }

    /// サイドバーを開くと、起こすことになるか。
    pub(super) fn opening_starts_agent(&self) -> bool {
        !self.is_in_agent_panel() && self.is_agent_fresh() && !self.is_agent_running()
    }

    /// 見せている会話の相手を起こして、挨拶を待つ。起こしすぎになるなら、ほかを休ませるか、断る。
    pub(super) fn start_agent(&mut self, launch: Launch) -> CommandResult {
        let agent = self.features.agent.current().ok_or(NOT_RUNNING)?;
        let (shown, opening) = (agent.shown, agent.opening(&launch));
        if let Some(paused) = self.make_room(Some(shown))? {
            self.echo(paused);
        }
        let task = Task::Agent {
            connection: launch.connection.clone(),
            dir: launch.dir.clone(),
            opening: opening.clone(),
        };
        let request = self.start(task, Some(shown), |e, answer, _| e.agent_answered(answer));
        // 起きたか、終わらせたら、要らない
        let is_starting = |e: &Self, slow| e.features.agent.iter().any(|agent| agent.waits_to_start(slow));
        let slow = self.wait_while(is_starting, SLOW_START, |e, answer, _| {
            if let Some(agent) =
                e.features.agent.iter_mut().find(|agent| agent.waits_to_start(answer.request))
            {
                agent.talk.is_slow = true;
                agent.version += 1;
            }
        });
        let folder = paths::abbreviate(&launch.dir, &self.env);
        if let Some(buffer) = self.buffers.get_mut(shown) {
            buffer.folder = Some(launch.dir.clone());
        }
        if let Some(agent) = self.features.agent.get_mut(shown) {
            agent.begin(request, launch, folder, &opening);
            agent.slow = Some(slow);
        }
        Ok(())
    }

    /// 端末でサインインしてきた。同じものを起こし直す。待たせた依頼は送らず、書く所に戻す。相手が前の話を覚えていないことがある。
    pub(super) fn start_agent_again(&mut self) -> CommandResult {
        let agent = self.features.agent.current().ok_or(NOT_RUNNING)?;
        if agent.talk.state != State::SigningIn {
            return Err(NO_SIGN_IN.into());
        }
        let launch = agent.launch.clone().ok_or(NOT_RUNNING)?;
        if !self.trusts_launch(&launch) {
            return Err(REFUSED.into());
        }
        let id = agent.shown;
        self.unqueue_all(id);
        self.end_agent(id);
        self.start_agent(launch)
    }

    /// 相手を終わらせ、その会話についての知らせも捨てる。
    pub(super) fn end_agent(&mut self, id: BufferId) {
        if let Some(agent) = self.features.agent.get_mut(id) {
            (agent.ending, agent.news) = (None, None);
        }
        self.cancel_agent(id);
    }

    /// 相手を終わらせる。まだ見ていない終わり方は残す。
    pub(super) fn cancel_agent(&mut self, id: BufferId) {
        let request = self.features.agent.get_mut(id).and_then(Conversation::finish);
        request.into_iter().for_each(|request| self.cancel(request));
    }

    pub(super) fn tell_agent(&mut self, order: Wish) -> CommandResult {
        let line = self.features.agent.current().ok_or(NOT_RUNNING)?.line()?;
        self.tell_on(line, order);
        Ok(())
    }

    pub(super) fn tell_on(&mut self, line: Line, order: Wish) {
        self.effects.push(Effect::Tell(line.request(), Order::Agent(order)));
    }

    /// 頼んでもやめなければ、もう 1 度で終わらせる。待たせていた依頼は、書く所に戻す。
    pub(super) fn stop_agent(&mut self) -> CommandResult {
        let agent = self.features.agent.current_mut().ok_or(NOT_RUNNING)?;
        let id = agent.shown;
        match agent.talk.state {
            State::Working => {
                let line = agent.line()?;
                agent.talk.stopping();
                agent.version += 1;
                self.tell_on(line, Wish::Stop);
            }
            State::Stopping | State::Starting | State::SigningIn => {
                self.end_agent(id);
                self.echo("Ended the agent");
            }
            State::Idle | State::Over => return Err("The agent is not doing anything".into()),
        }
        self.unqueue_all(id);
        Ok(())
    }

    fn agent_answered(&mut self, answer: Answer) {
        // 見せている会話とは限らない
        let Some(id) = self.features.agent.of(answer.request).map(|agent| agent.shown) else { return };
        // 何か届いたなら、取り寄せは済んでいる。過去の会話が届く間は、まだ起きる途中
        self.features.agent.get_mut(id).into_iter().for_each(|agent| agent.slow = None);
        let mut is_held = false;
        match answer.reply {
            Reply::Agent(events) if self.is_confused(id, &events) => {
                self.cancel_agent(id);
                self.hold_back(id, NOT_SENT, Status::Failed);
                if let Some(agent) = self.features.agent.get_mut(id) {
                    agent.talk.note(CONFUSED);
                    agent.ended(Status::Failed);
                }
            }
            Reply::Agent(events) => {
                let Some(agent) = self.features.agent.get_mut(id) else { return };
                let was_slow = std::mem::take(&mut agent.talk.is_slow);
                for event in events {
                    is_held |= agent.take(event);
                }
                // 前の話が届くたびに並べ直すと、長さの 2 乗の手間になる
                agent.version += u64::from(was_slow || !agent.talk.is_loading());
            }
            Reply::Ended(how) => {
                let Some(agent) = self.features.agent.get_mut(id) else { return };
                let needs_node = agent.talk.state == State::Starting && agent.uses_npx();
                agent.finish();
                agent.ended(if how.is_err() { Status::Failed } else { Status::Exited });
                if let Err(reason) = how {
                    agent.talk.note(reason);
                    needs_node.then(|| agent.talk.note(NODE));
                }
                self.unqueue_all(id);
            }
            _ => {}
        }
        if is_held {
            self.hold_back(id, NOT_SENT, Status::Failed);
        }
    }

    /// 開いた会話に、もう開いている会話と同じ番号を付けてきた。続けると、どちらの話か分からなくなる。
    fn is_confused(&self, id: BufferId, events: &[Event]) -> bool {
        events.iter().any(|event| matches!(event, Event::Opened { id: named, .. } if self.features.agent.is_taken(id, named)))
    }

    /// 待たせた依頼を送らずに書く所へ戻し、そのわけを会話に書く。
    fn hold_back(&mut self, id: BufferId, why: &str, how: Status) {
        if self.unqueue_all(id)
            && let Some(agent) = self.features.agent.get_mut(id)
        {
            agent.talk.note(why);
            agent.ended(how);
            agent.version += 1;
        }
    }

    /// 見せている会話について、周りが変わっていれば合わせる。
    fn fit_agent(&mut self) {
        let Some(agent) = self.features.agent.current() else { return };
        let is_shared = agent.dir().is_some_and(|dir| self.shares_folder(dir));
        // 話せる間に選び直したエージェントは、次の会話のもの
        let chosen = Some(&self.settings().agent).filter(|name| agent.is_running() && agent.chosen != **name);
        let chosen = chosen.cloned();
        let Some(agent) = self.features.agent.current_mut() else { return };
        chosen.into_iter().for_each(|name| agent.chosen = name);
        if agent.talk.shares_folder != is_shared {
            agent.talk.shares_folder = is_shared;
            agent.version += 1;
        }
    }

    /// 今できることを、キーと一緒に書く所の下に出す。
    fn show_what_can_be_done(&mut self) {
        if let Some(agent) = self.features.agent.current() {
            let actions = match agent.talk.state {
                _ if agent.talk.is_asking() => ANSWERS,
                State::Idle | State::Over => SENDS,
                _ => STOPS,
            };
            self.buffers.get_mut(agent.composer).into_iter().for_each(|buffer| buffer.actions = actions);
        }
    }

    /// 手が空いていれば、待っている依頼を送る。保存を頼んであれば、書けてから。
    fn send_queued(&mut self, id: BufferId) {
        let failures = self.files.failures;
        let Some(agent) = self.features.agent.get_mut(id) else { return };
        if agent.saves.iter().any(|(_, before)| *before != failures) {
            // 前の中身を見て働かせない
            return self.hold_back(id, "Not sent: a file could not be saved first", Status::Unsent);
        }
        if self.files.is_saving() {
            return;
        }
        agent.saves.clear();
        if agent.talk.state != State::Idle {
            return;
        }
        let Ok(line) = agent.line() else { return };
        let Some(taken) = agent.talk.dequeue() else { return };
        let (text, _) = self.with_names_now(id, taken);
        self.features.agent.get_mut(id).into_iter().for_each(|agent| agent.asked(text.clone()));
        self.tell_on(line, Wish::Say(text));
    }

    /// 打鍵か返事の後ごとに呼ばれる。送るのはどの会話からも、並べるのは見えているものだけ。
    pub(crate) fn keep_agent(&mut self) {
        let is_told_the_same = |a: &Conversation| !a.is_running() == (a.talk.state == State::Over);
        debug_assert!(self.features.agent.iter().all(is_told_the_same), "動いているかが食い違う");
        debug_assert!(self.features.agent.is_sound(), "見せるものが無いか、動かしすぎ");
        let all: Vec<_> = self.features.agent.iter().map(|agent| agent.shown).collect();
        all.into_iter().for_each(|id| self.send_queued(id));
        self.fit_agent();
        self.tell_news();
        self.show_what_can_be_done();
        self.draw_agent();
    }
}
