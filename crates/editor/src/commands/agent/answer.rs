//! 見えている問いに答える。会話の中を押す。

use std::ops::Range;
use std::path::Path;

use ::agent::{AnswerKind, Order as Wish, Press, State, question_name};

use super::{NOT_RUNNING, PANEL};
use crate::command::CommandResult;
use crate::display::{self, Rows};
use crate::editor::Editor;
use crate::environment::paths;
use crate::input::dispatch::Step;
use crate::model::listing::Spot;
use crate::model::view::View;
use crate::outside::files::{OpenPlan, OpenUse, Pane};
use crate::outside::host::Host;

const NOTHING: &str = "Nothing to press here";
const ELSEWHERE: &str = "Another conversation is asking: C-c C-b goes to it";
const CRAMPED: &str = "Widen the sidebar to read what is asked";
pub(super) const NO_SIGN_IN: &str = "The agent does not wait for a sign-in any more";

impl Editor {
    /// 見えている問いの、いちばん上のものに、キーで答える。見えていなければ答えず、まず見せる。
    pub(super) fn answer_agent(&mut self, kind: AnswerKind, host: &mut dyn Host) -> CommandResult {
        let agent = self.features.agent.current().ok_or(NOT_RUNNING)?;
        let (shown, all): (_, Vec<_>) = (agent.shown, agent.talk.questions().cloned().collect());
        let first = all.first().ok_or_else(|| {
            let is_elsewhere = self.features.agent.iter().any(|agent| agent.talk.is_asking());
            if is_elsewhere { ELSEWHERE } else { "Nothing is asked" }
        })?;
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
                    if let Some(agent) = self.features.agent.current_mut() {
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
        let buffer = &self.buffers[self.features.agent.current()?.shown];
        let (form, name) = (buffer.form()?, question_name(id));
        let (_, line) = form.anchors.iter().find(|(anchor, _)| *anchor == name)?;
        let is_of =
            |link: &str| matches!(Press::parse(link), Some(Press::Answer { question, .. }) if question == id);
        let (last, _) = form.links.iter().rfind(|(_, link)| is_of(link))?;
        Some(buffer.text().line_start(*line)..last.start)
    }

    /// 出ているが、折り返せないほど狭い。右が切れて、読めない。
    fn is_agent_cramped(&mut self, host: &dyn Host) -> bool {
        let window = self.features.agent.current().and_then(|a| self.panel_showing(a.shown));
        window.is_some_and(|window| self.with_rows(window, host, |rows, _| rows.is_wrapping()) == Some(false))
    }

    /// 使う人に、その問いが、今のとおりに見えているか。長い問いは、始まりを見せた後に、答えの所が見えていればよい。
    fn shows_question(&mut self, id: u64, host: &dyn Host) -> bool {
        let agent = self.features.agent.current().filter(|a| a.talk.asks_as_in(&a.seen, id));
        let is_read = agent
            .and_then(|a| a.read.as_ref().map(|(read, talk)| *read == id && a.talk.asks_as_in(talk, id)))
            .unwrap_or(false);
        let window = agent.and_then(|a| self.panel_showing(a.shown));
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
        let agent = self.features.agent.current_mut().ok_or(NOT_RUNNING)?;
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
        self.features.agent.current().is_some_and(|a| a.shown == self.view().buffer)
    }

    /// 会話の中の、押せる所を押す。
    pub(in crate::commands) fn press_agent_talk(&mut self, link: &str, host: &mut dyn Host) -> CommandResult {
        let agent = self.features.agent.current_mut().ok_or(NOT_RUNNING)?;
        match Press::parse(link).ok_or(NOTHING)? {
            Press::Answer { question, answer } => return self.reply_to_agent(question, answer, host),
            Press::Fold(entry) => {
                agent.talk.fold(entry);
                agent.version += 1;
            }
            Press::Unqueue(id) => {
                let text = agent.talk.unqueue(id).ok_or("Already sent")?;
                agent.saves.retain(|(waiting, _)| *waiting != id);
                agent.version += 1;
                let now = agent.shown;
                self.give_back(now, vec![text]);
            }
            Press::SignIn(method) => {
                if agent.talk.state != State::SigningIn {
                    return Err(NO_SIGN_IN.into());
                }
                let line = agent.line()?;
                agent.talk.state = State::Starting;
                agent.talk.sign_in.clear();
                agent.version += 1;
                self.tell_on(line, Wish::SignIn(method));
            }
            Press::StartAgain => return self.start_agent_again(),
            Press::Open { path, line } => return self.open_from_talk(&path, line),
            Press::Compare { entry, file } => {
                let files = agent.talk.edited(entry).ok_or(NOTHING)?.to_vec();
                return self.compare_with_head(files, file);
            }
            Press::Changes(entry) => {
                let first = agent.talk.edited(entry).and_then(<[_]>::first).ok_or(NOTHING)?.clone();
                return self.show_repository_of(&first);
            }
            Press::Link(to) => {
                let form = self.buffer().form().cloned().ok_or(NOTHING)?;
                return self.open_link(&to, &form, host);
            }
        }
        Ok(())
    }

    fn open_from_talk(&mut self, path: &Path, line: Option<usize>) -> CommandResult {
        let root = self.buffer().dir().unwrap_or_else(|| self.current_dir());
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
}
