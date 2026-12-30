//! 書き換えたファイルを、間をおいて保存する。
//!
//! 時間を計るのは、保存していない変更がある間だけ。尋ねることはしない。書けなければ知らせて、次の機会を待つ。

use std::path::PathBuf;
use std::time::Duration;

use crate::editor::Editor;
use crate::event::Request;
use crate::model::buffer::{BufferId, Outside};
use crate::outside::files::Saves;

#[derive(Debug, Default)]
pub(crate) struct AutoSave {
    /// 計っている分数と、約束。
    running: Option<(usize, Request)>,
}

impl Editor {
    pub(crate) fn keep_auto_save(&mut self) {
        let settings = self.settings();
        let minutes = settings.auto_save.then_some(settings.auto_save_interval);
        let minutes = minutes.filter(|_| self.buffers.iter().any(|(id, _)| self.auto_saved(id).is_some()));
        if self.auto_save.running.map(|(at, _)| at) == minutes {
            return;
        }
        if let Some((_, request)) = self.auto_save.running.take() {
            self.cancel(request);
        }
        let Some(minutes) = minutes else { return };
        let request = self.wait(Duration::from_secs(minutes as u64 * 60), |e, _, _| {
            e.auto_save.running = None;
            let due = e.buffers.ids().filter_map(|id| Some((id, e.auto_saved(id)?)));
            for (id, path) in due.collect::<Vec<_>>() {
                // 名前を変えている途中なら、次の機会に書く
                let _ = e.save(id, path, Saves::Unasked);
            }
        });
        self.auto_save.running = Some((minutes, request));
    }

    /// 自動で保存してよければ、その先。外でも変わっているものは、使う人が決めるまで触らない。
    fn auto_saved(&self, id: BufferId) -> Option<PathBuf> {
        let buffer = &self.buffers[id];
        let is_free = buffer.is_modified()
            && !buffer.read_only
            && buffer.outside == Outside::Same
            && !self.is_saving(id);
        buffer.path.clone().filter(|_| is_free)
    }
}
