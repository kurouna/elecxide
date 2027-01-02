//! 会話が見えていない間に、気付いてもらう。
//!
//! 頼まれなくても出るものなので、出すのは、エージェントの名前と決まった言葉だけ。題も、依頼も、ファイルの名前も出さない。
//! 画面を共有していることがある。

use ::agent::State;

use super::conversation::Conversation;
use super::{PANEL, SHOW_NOTICE};
use crate::display::mode_line::Notice;
use crate::editor::Editor;
use crate::event::Effect;

/// 会話の様子。上のものほど、先に知らせる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Status {
    /// 使う人の答えか、サインインを待っている。
    Asks,
    /// 番が誤りで止まったか、プロセスが落ちた。
    Failed,
    /// 保存できなかったので、依頼を送らなかった。
    Unsent,
    /// プロセスが、誤りなしに終わった。
    Exited,
    Done,
    Working,
}

impl Status {
    /// モードラインの印。
    fn mark(self) -> &'static str {
        match self {
            Self::Asks => "asks",
            Self::Failed | Self::Unsent => "failed",
            Self::Exited => "exited",
            Self::Done => "done",
            Self::Working => "working",
        }
    }

    /// 変わったときに 1 度だけ知らせる文。
    fn news(self) -> Option<&'static str> {
        match self {
            Self::Asks => Some("is asking you something"),
            Self::Failed => Some("has stopped with an error"),
            Self::Exited => Some("has ended"),
            Self::Done => Some("has finished"),
            // 何を保存できなかったかが、もうエコー行に出ている
            Self::Unsent | Self::Working => None,
        }
    }
}

impl Conversation {
    /// 起こしている途中、仕事の途中、やめている途中か、待たせた依頼がある。問いの答えを待っている間も、仕事は終わっていない。
    pub(in crate::commands) fn is_working(&self) -> bool {
        matches!(self.talk.state, State::Starting | State::Working | State::Stopping)
            || self.talk.queue().len() > 0
    }

    /// 番かプロセスが終わった。見ていない誤りは、後のものが終わっても残す。
    pub(super) fn ended(&mut self, how: Status) {
        self.ending = self.ending.into_iter().chain([how]).min();
        self.news = Some(how);
    }

    /// 前に知らせてから、新しく起きたこと。
    fn take_news(&mut self) -> Option<&'static str> {
        let is_asking = self.status() == Some(Status::Asks);
        let was_asking = std::mem::replace(&mut self.told_asking, is_asking);
        let asked = is_asking && !was_asking;
        // 待たせた依頼が続くうちは、終わりではない
        let ended = self.news.take().filter(|how| *how != Status::Done || !self.is_working());
        asked.then_some(Status::Asks).or(ended)?.news()
    }

    /// 一覧に出す様子。印と同じ言葉に、印の出ないものを足す。
    pub(super) fn state_shown(&self) -> &'static str {
        match self.status() {
            // 印は、見ていない終わり方のまま。どれを休ませたかは、ここでだけ分かる
            _ if self.is_paused => "paused",
            Some(status) => status.mark(),
            None if self.is_running() => "idle",
            None => "exited",
        }
    }

    fn status(&self) -> Option<Status> {
        let asks = self.talk.is_asking() || self.talk.state == State::SigningIn;
        let working = self.is_working().then_some(Status::Working);
        // 無い (`None`) は、何よりも小さい
        [asks.then_some(Status::Asks), working, self.ending].into_iter().flatten().min()
    }
}

impl Editor {
    /// 様子が変わっていれば知らせ、会話が見えていれば、終わり方を見たことにする。
    pub(super) fn tell_news(&mut self) {
        let now = self.features.agent.current().map(|agent| agent.shown);
        let visible = now.filter(|id| self.panel_showing(*id).is_some());
        let mut news = Vec::new();
        for agent in self.features.agent.iter_mut() {
            let is_visible = visible == Some(agent.shown);
            news.extend(agent.take_news().map(|what| (agent.name.clone(), what, is_visible)));
            agent.ending.take_if(|_| is_visible);
        }
        for (who, what, is_visible) in news {
            // 見えているなら、会話を見れば分かる
            if !is_visible {
                self.echo(format!("{who} {what}"));
            }
            // 別のアプリを使っていれば、見えている会話にも気付かない
            if self.settings().agent_notifications {
                self.effects.push(Effect::Notify { who, what });
            }
        }
    }

    /// 見えていない会話のうち、いちばん急ぐもの。
    fn urgent_conversation(&self) -> Option<(Status, &Conversation)> {
        let hidden = self.features.agent.iter().filter(|agent| self.panel_showing(agent.shown).is_none());
        hidden.filter_map(|agent| Some((agent.status()?, agent))).min_by_key(|(status, _)| *status)
    }

    /// 本文のモードラインに出す印。知らせることのある会話がどれも見えていれば `None`。
    pub(crate) fn agent_notice(&self) -> Option<Notice> {
        let (status, agent) = self.urgent_conversation()?;
        Some(Notice {
            command: SHOW_NOTICE,
            text: format!("{} {}", agent.name, status.mark()),
            is_vital: status < Status::Done,
            is_spoken: status != Status::Working,
        })
    }

    /// 印の会話を出す。隠すことはしない。
    pub(super) fn show_notice(&mut self) -> Result<(), String> {
        self.features.agent.current().ok_or("No conversation yet")?;
        if let Some(id) = self.urgent_conversation().map(|(_, agent)| agent.shown) {
            self.show_conversation(id);
        }
        self.open_panel(&PANEL);
        Ok(())
    }
}
