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
    /// 誤りで止まった。
    Failed,
    /// 保存できなかったので、依頼を送らなかった。
    Unsent,
    /// プロセスが終わった。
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
        let Some(agent) = &mut self.features.agent else { return };
        let news = agent.take_news().map(|what| (agent.name.clone(), what));
        let shown = agent.shown;
        let is_shown = self.panel_showing(shown).is_some();
        if let Some(agent) = self.features.agent.as_mut().filter(|_| is_shown) {
            agent.ending = None;
        }
        let Some((who, what)) = news else { return };
        // 見えているなら、会話を見れば分かる
        if !is_shown {
            self.echo(format!("{who} {what}"));
        }
        // 別のアプリを使っていれば、見えている会話にも気付かない
        if self.settings().agent_notifications {
            self.effects.push(Effect::Notify { who, what });
        }
    }

    /// 本文のモードラインに出す印。会話が見えていれば `None`。
    pub(crate) fn agent_notice(&self) -> Option<Notice> {
        let agent = self.features.agent.as_ref()?;
        if self.panel_showing(agent.shown).is_some() {
            return None;
        }
        let status = agent.status()?;
        Some(Notice {
            command: SHOW_NOTICE,
            text: format!("{} {}", agent.name, status.mark()),
            is_vital: status < Status::Done,
            is_spoken: status != Status::Working,
        })
    }

    /// 印の会話を出す。隠すことはしない。
    pub(super) fn show_notice(&mut self) -> Result<(), String> {
        self.features.agent.as_ref().ok_or("No conversation yet")?;
        self.open_panel(&PANEL);
        Ok(())
    }
}
