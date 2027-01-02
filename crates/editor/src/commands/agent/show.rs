//! 会話を見せる。並べるのは裏の仕事で、前の返事が来てから、次を頼む。

use ::agent::Talk;

use super::conversation::Drawing;
use crate::commands::preview::looks::{Looks, ink};
use crate::display;
use crate::editor::Editor;
use crate::event::{Manuscript, Reply, Task};
use crate::model::buffer::BufferId;
use crate::model::view::View;
use crate::outside::host::Host;
use crate::outside::jobs::Answer;
use crate::window::layout::WindowId;

impl Editor {
    /// 出ている会話か配色が変わっていれば、並べ直す。
    pub(super) fn draw_agent(&mut self) {
        let Some(agent) = self.features.agent.current() else { return };
        let (shown, settings) = (agent.shown, self.settings());
        let dir = Some(&*agent.talk.root);
        let is_now =
            agent.drawn.as_ref().is_some_and(|(v, looks)| *v == agent.version && looks.is(settings, dir));
        if is_now || agent.drawing.is_some() || self.panel_showing(shown).is_none() {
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
        self.features.agent.current_mut().into_iter().for_each(|a| a.drawing = Some(drawing(&a.talk)));
    }

    /// 終わりを見ていれば、続きを見せる。読み返しているか、選んでいれば、動かさない。
    fn agent_drawn(&mut self, answer: Answer, host: &mut dyn Host) {
        // 並べている間に、別の会話に替わったかもしれない
        let owner = answer.owner.and_then(|id| self.features.agent.get_mut(id));
        let Some(agent) = owner else { return };
        let Reply::Typeset { sheet, drawings } = answer.reply else { return };
        agent.drawings = drawings;
        if let Some(drawing) = &agent.drawing {
            agent.seen = drawing.talk.clone();
        }
        if answer.is_last {
            agent.drawn = agent.drawing.take().map(|done| (done.version, done.looks));
        }
        let shown = agent.shown;
        let window = self.panel_showing(shown);
        let end = self.buffers[shown].text().len();
        // 選んでいるなら、写そうとしている。終わりを動かすと、写るものが変わる
        let is_at_end = |v: &View| v.cursor == end && !v.is_mark_active();
        let at_end = window.filter(|window| self.windows.view(*window).is_some_and(is_at_end));
        let is_seen = at_end.and_then(|window| {
            self.with_rows(window, host, |rows, view| display::is_cursor_visible(rows, view))
        });
        if let Some(buffer) = self.buffers.get_mut(shown) {
            buffer.show_sheet(*sheet);
        }
        self.follow_edits();
        // 送って離れた所を見ていても、終わりに居ることは覚えておく。戻れば、また追う
        if at_end.is_some() {
            let windows = self.go_to_end_of(shown);
            self.display.reveals.extend(windows.into_iter().filter(|_| is_seen == Some(true)));
        }
    }

    pub(super) fn show_end_of_talk(&mut self) {
        let now = self.features.agent.current().map(|agent| agent.shown);
        now.into_iter().for_each(|shown| self.show_end_of(shown));
    }

    fn show_end_of(&mut self, shown: BufferId) {
        let windows = self.go_to_end_of(shown);
        // 使う人が終わりを見に行く。選んだままだと、選択が終わりまで伸び、続きも追わない
        windows.iter().for_each(|window| _ = self.doc_of(*window).map(|mut doc| doc.clear_mark()));
        self.display.reveals.extend(windows);
    }

    /// 見せているペインを返す。
    fn go_to_end_of(&mut self, shown: BufferId) -> Vec<WindowId> {
        let end = self.buffers[shown].text().len();
        self.windows.place_cursors(shown, &self.buffers[shown], end)
    }
}
