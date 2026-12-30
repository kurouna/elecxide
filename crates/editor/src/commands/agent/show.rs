//! 会話を見せる。並べるのは裏の仕事で、前の返事が来てから、次を頼む。

use ::agent::Talk;

use super::session::Drawing;
use crate::commands::preview::looks::{Looks, ink};
use crate::display;
use crate::editor::Editor;
use crate::event::{Manuscript, Reply, Task};
use crate::outside::host::Host;
use crate::outside::jobs::Answer;

impl Editor {
    /// 出ている会話か配色が変わっていれば、並べ直す。
    pub(super) fn draw_agent(&mut self) {
        let Some(agent) = &self.features.agent else { return };
        let (shown, settings) = (agent.shown, self.settings());
        let dir = Some(&*agent.talk.root);
        let is_now =
            agent.drawn.as_ref().is_some_and(|(v, looks)| *v == agent.version && looks.is(settings, dir));
        if is_now || agent.drawing.is_some() || self.features.panels.pane_of(shown).is_none() {
            return;
        }
        let (version, looks) = (agent.version, Looks::of(settings, dir));
        let task = Task::Typeset {
            manuscript: Manuscript::Talk(Box::new(agent.talk.clone())),
            ink: ink(settings),
            dir: None,
            drawings: agent.drawings.clone(),
        };
        self.start(task, Some(shown), |e, answer, host| e.agent_drawn(answer, host));
        let drawing = |talk: &Talk| Drawing { version, looks: looks.clone(), talk: talk.clone() };
        self.features.agent.iter_mut().for_each(|a| a.drawing = Some(drawing(&a.talk)));
    }

    /// 終わりを見ていれば、続きを見せる。読み返していれば、動かさない。
    fn agent_drawn(&mut self, answer: Answer, host: &mut dyn Host) {
        let Some(agent) = &mut self.features.agent else { return };
        let Reply::Typeset { sheet, drawings } = answer.reply else { return };
        agent.drawings = drawings;
        if let Some(drawing) = &agent.drawing {
            agent.seen = drawing.talk.clone();
        }
        if answer.is_last {
            agent.drawn = agent.drawing.take().map(|done| (done.version, done.looks));
        }
        let shown = agent.shown;
        let window = self.features.panels.pane_of(shown);
        let follows = window.filter(|window| {
            let end = self.buffers[shown].text().len();
            let is_at_end = self.windows.view(*window).is_some_and(|v| v.cursor == end);
            is_at_end
                && self.with_rows(*window, host, |rows, view| display::is_cursor_visible(rows, view))
                    == Some(true)
        });
        if let Some(buffer) = self.buffers.get_mut(shown) {
            buffer.show_sheet(*sheet);
        }
        self.follow_edits();
        if follows.is_some() {
            self.show_end_of_talk();
        }
    }

    pub(super) fn show_end_of_talk(&mut self) {
        let Some(shown) = self.features.agent.as_ref().map(|a| a.shown) else { return };
        let end = self.buffers[shown].text().len();
        let windows = self.windows.place_cursors(shown, &self.buffers[shown], end);
        self.display.reveals.extend(windows);
    }
}
