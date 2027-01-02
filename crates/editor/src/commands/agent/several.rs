//! 2 つ以上の会話。どれを見せ、どれを残し、どれを休ませるか。
//!
//! 見せるのはいつも 1 つで、使う人の入力は、見せている会話 (`current`) についてのもの。相手から届くものは、
//! 頼んだときの会話に入れる (`of` と `get`)。見せている会話に入れると、替えた直後に届いたものが、別の会話に混ざる。

use std::path::Path;

use ::agent::{Past, State};
use constants::agent::{RUNNING_MAX, TALKS_MAX};

use super::choose::labelled;
use super::conversation::Conversation;
use super::launch::{FOLDER, Launch, TRUST, ask_about, subject, trusted};
use super::{CLOSE, NEW, PANEL, SWITCH};
use crate::command::{Accepts, ArgSpec, CommandResult, CommandSpec, Picker, Source};
use crate::commands::WINDOWS;
use crate::commands::prompt::yes_or_no;
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::Request;
use crate::model::buffer::BufferId;

const NO_TALK: &str = "No conversation yet";
const PAUSED: &str = "Paused an idle conversation to make room: anything it was running has stopped";
const WAS_PAUSED: &str =
    "Paused to make room: it continues when you send a message. Anything it was running has stopped.";

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(NEW, "Start a new conversation with the agent; C-u asks for the folder", WINDOWS, |c| {
        if c.prefix.is_some() {
            let dir = c.arg(1).to_owned();
            return ask_about(c, &dir);
        }
        // 起こせないなら、前の話を残す
        let launch = trusted(c)?;
        c.editor.open_panel(&PANEL);
        c.editor.open_conversation(launch, None)
    })
    .subject(|e| subject(e, NEW))
    // 断られるなら、信頼してよいかを尋ねる前に。起こすものが決まらなければ、そのわけを後で伝える
    .requires(|e| e.launch(NEW).map_or(Ok(()), |launch| e.fate_to_open(&launch, None).map(|_| ())))
    .args(&[TRUST, FOLDER]),
    CommandSpec::new(SWITCH, "Go to another open conversation with the coding agent", WINDOWS, |c| {
        let all = c.editor.features.agent.iter();
        let id = all.map(|agent| agent.shown).find(|id| name_of(*id) == c.arg(0)).ok_or(NO_TALK)?;
        c.editor.show_conversation(id);
        c.editor.open_panel(&PANEL);
        Ok(())
    })
    .requires(|e| {
        let has_others = e.features.agent.len() > 1;
        has_others.then_some(()).ok_or_else(|| "No other conversation is open".into())
    })
    .args(&[ArgSpec::new(
        Source::Pick(&Picker {
            history: "",
            candidates: |ask, typed| {
                let all = ask.editor.listed_conversations();
                labelled(all.iter().map(|(id, label)| (&**id, label.clone())), typed)
            },
            accepts: Accepts::One,
            select: |_, _, all| (!all.is_empty()).then_some(0),
        }),
        |_| "Conversation: ".into(),
    )]),
    CommandSpec::new(CLOSE, "Close this conversation with the coding agent", WINDOWS, |c| {
        if c.arg(0) != "n" {
            c.editor.close_conversation();
        }
        Ok(())
    })
    .requires(|e| e.features.agent.current().map(|_| ()).ok_or_else(|| NO_TALK.into()))
    .args(&[yes_or_no(|ask| {
        let agent = ask.editor.features.agent.current();
        let name = agent.map_or("The agent", Conversation::name);
        if agent.is_some_and(Conversation::is_working) {
            format!("{name} is still working: stop it and close? (y or n) ")
        } else {
            "You cannot open this conversation again: close it? (y or n) ".into()
        }
    })
    .needed(|ask| {
        let agent = ask.editor.features.agent.current();
        agent
            .is_some_and(|a| !a.is_unused() && (a.is_working() || a.talk.has_words() && !a.is_listed_later()))
    })]),
];

/// 一覧で選ぶときの値。
fn name_of(id: BufferId) -> String {
    id.0.to_string()
}

/// 開いている会話。始めた順。会話は、それを見せるバッファで見分ける。
#[derive(Debug, Default)]
pub(in crate::commands) struct Conversations {
    all: Vec<Conversation>,
    /// 見せているもの。1 つでもあれば、必ずどれかを指す。
    current: Option<BufferId>,
    /// 見せるたびに増える。
    clock: u64,
}

impl Conversations {
    /// 見せている会話。使う人の入力は、これについてのもの。
    pub fn current(&self) -> Option<&Conversation> {
        self.get(self.current?)
    }

    pub fn current_mut(&mut self) -> Option<&mut Conversation> {
        self.get_mut(self.current?)
    }

    pub fn get(&self, id: BufferId) -> Option<&Conversation> {
        self.all.iter().find(|agent| agent.shown == id)
    }

    pub fn get_mut(&mut self, id: BufferId) -> Option<&mut Conversation> {
        self.all.iter_mut().find(|agent| agent.shown == id)
    }

    /// `request` で動いている相手との会話。
    pub fn of(&mut self, request: Request) -> Option<&mut Conversation> {
        self.all.iter_mut().find(|agent| agent.is_of(request))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Conversation> {
        self.all.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Conversation> {
        self.all.iter_mut()
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    /// `id` の会話に相手の付けた番号 `named` が、開いているほかの会話のもの。
    pub fn is_taken(&self, id: BufferId, named: &str) -> bool {
        let launch = self.get(id).and_then(|agent| agent.launch.as_ref());
        let mut others = self.all.iter().filter(|agent| agent.shown != id);
        launch.is_some_and(|launch| others.any(|agent| agent.is_about(named, launch)))
    }

    /// 何番目か。1 から数える。
    pub fn place_of(&self, id: BufferId) -> Option<usize> {
        self.all.iter().position(|agent| agent.shown == id).map(|at| at + 1)
    }

    pub fn add(&mut self, new: Conversation) {
        self.current = self.current.or(Some(new.shown));
        self.all.push(new);
    }

    fn remove(&mut self, id: BufferId) -> Option<Conversation> {
        let at = self.all.iter().position(|agent| agent.shown == id)?;
        self.current.take_if(|current| *current == id);
        Some(self.all.remove(at))
    }

    /// 1 つでもあれば見せるものがあり、同じものは 2 つ無く、動かしすぎていない。
    pub fn is_sound(&self) -> bool {
        let is_twice =
            |(n, one): (usize, &Conversation)| self.all[..n].iter().any(|other| one.is_same(other));
        self.current().is_some() != self.all.is_empty()
            && !self.all.iter().enumerate().any(is_twice)
            && self.all.iter().filter(|agent| agent.is_running()).count() <= RUNNING_MAX
    }

    /// 見せていないもの。前に使ったものが先。
    fn others(&self) -> Vec<&Conversation> {
        let mut all: Vec<_> = self.all.iter().filter(|agent| Some(agent.shown) != self.current).collect();
        all.sort_by_key(|agent| std::cmp::Reverse(agent.used));
        all
    }

    /// `instead` が場所を空けるなら、それを除いて数え、多すぎれば、休ませるものを返す。
    pub fn to_pause(&self, instead: Option<BufferId>) -> Result<Option<BufferId>, String> {
        let running = || self.all.iter().filter(|a| a.is_running() && Some(a.shown) != instead);
        if running().count() < RUNNING_MAX {
            return Ok(None);
        }
        let hidden = running().filter(|agent| Some(agent.shown) != self.current);
        let oldest = hidden.filter(|agent| agent.can_be_paused()).min_by_key(|agent| agent.used);
        oldest.map(|agent| Some(agent.shown)).ok_or_else(|| {
            format!(
                "{RUNNING_MAX} conversations are running: \
                switch to one with C-c C-b and close it with M-x {CLOSE}"
            )
        })
    }
}

/// 別の会話を始めるとき、今のものをどうするか。
#[derive(Debug, PartialEq)]
enum Fate {
    /// まだ何も話していないので、そのまま使う。
    Used,
    /// 捨てて、同じ所で始める。
    Replaced,
    /// 残して、別に始める。言葉は、そのわけ。
    Kept(String),
}

impl Conversation {
    fn fate(&self, launch: &Launch, past: Option<&Past>) -> Fate {
        let waits = self.talk.queue().len() > 0;
        if self.is_unused() {
            let is_ready = matches!(self.talk.state, State::Starting | State::Idle);
            // 過去の会話は、前の話が届く前でも、新しい会話ではない
            let is_same = self.launch.as_ref() == Some(launch) && past.is_none() && !self.goes_on();
            return if is_ready && is_same { Fate::Used } else { Fate::Replaced };
        }
        if self.talk.is_busy() || self.talk.is_asking() || waits {
            return Fate::Kept(format!("{} keeps working: C-c C-b goes back to it", self.name));
        }
        if self.talk.has_words() && !self.is_listed_later() {
            return Fate::Kept(format!(
                "Kept the previous conversation: {} cannot reopen it later",
                self.name
            ));
        }
        Fate::Replaced
    }

    /// まだ何も話していない。待たせた依頼は、送ったつもりのもの。
    fn is_unused(&self) -> bool {
        self.is_fresh() && self.talk.queue().len() == 0
    }

    /// 手が空いていて、後で続きから起こせる。
    fn can_be_paused(&self) -> bool {
        self.talk.state == State::Idle && self.talk.queue().len() == 0 && self.can_go_on_later()
    }
}

impl Editor {
    /// 空の会話を足す。見せるのは、まだほかに無いときだけ。
    pub(super) fn add_conversation(&mut self) -> BufferId {
        let buffers = self.agent_buffers();
        let new = Conversation::new(self.settings().agent.clone(), buffers);
        let id = new.shown;
        self.features.agent.add(new);
        id
    }

    /// この会話を見せる。尋ねている途中なら、やめる。前の会話についての問いなので。
    pub(super) fn show_conversation(&mut self, id: BufferId) {
        if self.mode.prompt().is_some() {
            self.abort_minibuffer();
        }
        let chosen = self.settings().agent.clone();
        let agents = &mut self.features.agent;
        (agents.current, agents.clock) = (Some(id), agents.clock + 1);
        let clock = agents.clock;
        if let Some(agent) = agents.current_mut() {
            (agent.chosen, agent.used) = (chosen, clock);
        }
        self.reseat_panel(&PANEL);
    }

    /// 別の会話を始めるとき、今のものをどうするか。始められないなら、何も変えずに断る。
    fn fate_to_open(&self, launch: &Launch, past: Option<&Past>) -> Result<Fate, String> {
        let agents = &self.features.agent;
        let Some(now) = agents.current() else { return Ok(Fate::Replaced) };
        let fate = now.fate(launch, past);
        match fate {
            Fate::Used => {}
            Fate::Replaced => _ = agents.to_pause(Some(now.shown))?,
            Fate::Kept(_) if agents.len() >= TALKS_MAX => {
                return Err(format!("{TALKS_MAX} conversations are open: close one with M-x {CLOSE}"));
            }
            Fate::Kept(_) => _ = agents.to_pause(None)?,
        }
        Ok(fate)
    }

    /// 新しい会話か、`past` の続きを始める。今の会話は、失うものがあれば残す。書きかけは持って行く。
    pub(super) fn open_conversation(&mut self, launch: Launch, past: Option<&Past>) -> CommandResult {
        let id = self.features.agent.current().ok_or(NO_TALK)?.shown;
        let kept = match self.fate_to_open(&launch, past)? {
            Fate::Used => return Ok(()),
            Fate::Replaced => None,
            Fate::Kept(why) => Some(why),
        };
        let paused = self.make_room(kept.is_none().then_some(id))?;
        if kept.is_some() {
            let new = self.add_conversation();
            self.move_draft(id, new, &launch.dir);
            self.show_conversation(new);
        } else {
            self.end_agent(id);
            self.rename_added(id, &launch.dir);
        }
        self.features.agent.current_mut().into_iter().for_each(|agent| agent.clear(launch.clone(), past));
        self.start_agent(launch)?;
        let told: Vec<_> = kept.into_iter().chain(paused.map(str::to_owned)).collect();
        if !told.is_empty() {
            self.echo(told.join(". "));
        }
        Ok(())
    }

    /// 動いているほかの会話のフォルダが、`dir` と同じか、一方がもう一方の中にある。
    pub(super) fn shares_folder(&self, dir: &Path) -> bool {
        let others = self.features.agent.others().into_iter().filter(|agent| agent.is_running());
        let is_in = |a: &Path, b: &Path| paths::below(a, b, &self.env).is_some();
        others.filter_map(Conversation::dir).any(|other| is_in(other, dir) || is_in(dir, other))
    }

    /// 1 つ起こせるようにする。休ませたなら、伝える言葉を返す。`instead` は、起こす代わりに終わるもの。
    pub(super) fn make_room(&mut self, instead: Option<BufferId>) -> Result<Option<&'static str>, String> {
        let Some(id) = self.features.agent.to_pause(instead)? else { return Ok(None) };
        self.cancel_agent(id);
        if let Some(agent) = self.features.agent.get_mut(id) {
            agent.is_paused = true;
            agent.talk.note(WAS_PAUSED);
        }
        Ok(Some(PAUSED))
    }

    /// 書きかけと、それに名前を足したファイルを、`dir` で働く別の会話へ移す。返すのは、移した文。
    fn move_draft(&mut self, from: BufferId, to: BufferId, dir: &Path) -> String {
        let added = self.features.agent.get(from).map(|agent| agent.added.clone()).unwrap_or_default();
        let named = self.rename_added(from, dir);
        let text = self.composed_in(from);
        // 前に送った依頼を戻したときのために、元の名前も残す
        if let Some(agent) = self.features.agent.get_mut(from) {
            agent.added = added;
        }
        self.compose(from, "");
        if !text.is_empty() {
            self.put_before(to, vec![text.clone()]);
        }
        if let Some(agent) = self.features.agent.get_mut(to) {
            named.into_iter().for_each(|one| agent.add(one, dir.to_owned()));
        }
        text
    }

    /// 今の会話を閉じて、前に使ったものを見せる。無ければ、空のもの。送っていない依頼は、そこへ移す。
    fn close_conversation(&mut self) {
        let Some(id) = self.features.agent.current().map(|agent| agent.shown) else { return };
        let next = self.features.agent.others().first().map(|agent| agent.shown);
        let next = next.unwrap_or_else(|| self.add_conversation());
        self.unqueue_all(id);
        self.end_agent(id);
        let both = [next, id].into_iter().filter_map(|id| self.features.agent.get(id));
        // どちらにも無ければ、フォルダから見た名前も書いていない
        let dir = both.filter_map(|agent| agent.dir().or(agent.named_in.as_deref())).next();
        let dir = dir.map(Path::to_owned).unwrap_or_default();
        let draft = self.move_draft(id, next, &dir);
        self.show_conversation(next);
        // 消してしまっても、`M-p` で出せる
        self.features.agent.get_mut(next).into_iter().for_each(|agent| agent.sent.push(&draft));
        if let Some(closed) = self.features.agent.remove(id) {
            [closed.shown, closed.composer].into_iter().for_each(|buffer| self.remove_buffer(buffer));
            // 隠れていても閉じられるので、どれを閉じたかを言う
            self.echo(format!("Closed {}", closed.label()));
        }
    }

    /// 選ぶときの値と、見せる言葉。今のものは最後。
    fn listed_conversations(&self) -> Vec<(String, String)> {
        let agents = &self.features.agent;
        let label = |agent: &Conversation| {
            let dir =
                agent.dir().map(|dir| ::agent::visible(&paths::abbreviate(dir, &self.env)).into_owned());
            let parts = [agent.state_shown(), &agent.name, &agent.label(), &dir.unwrap_or_default()];
            (name_of(agent.shown), parts.join("  ").trim_end().to_owned())
        };
        agents.others().into_iter().chain(agents.current()).map(label).collect()
    }
}
