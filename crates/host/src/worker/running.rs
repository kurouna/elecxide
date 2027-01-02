//! 走っている仕事と、それに伝える口。

use std::sync::Arc;
use std::time::Instant;

use editor::{Request, Task};

use crate::process::control::Control;

#[derive(Default)]
pub struct Running(Vec<Entry>);

struct Entry {
    request: Request,
    control: Arc<Control>,
    is_one_at_a_time: bool,
}

impl Running {
    /// 始める仕事の口と、先に終わるのを待つもの。止めたのにまだ終わっていないものは、いくつあっても、すべて待つ。
    pub fn add(&mut self, request: Request, task: &Task) -> (Arc<Control>, Vec<Arc<Control>>) {
        // 終わった仕事は、もう誰も聞いていない
        self.0.retain(|entry| Arc::strong_count(&entry.control) > 1);
        let is_one_at_a_time = task.is_one_at_a_time();
        let is_before =
            |before: &&Entry| is_one_at_a_time && before.is_one_at_a_time && before.control.is_stopped();
        let after = self.0.iter().filter(is_before).map(|entry| entry.control.clone()).collect();
        let control = Arc::new(Control::default());
        self.0.push(Entry { request, control: control.clone(), is_one_at_a_time });
        (control, after)
    }

    pub fn of(&self, request: Request) -> impl Iterator<Item = &Control> {
        self.0.iter().filter(move |entry| entry.request == request).map(|entry| &*entry.control)
    }

    pub fn stop(&self) {
        self.0.iter().for_each(|entry| entry.control.stop());
    }

    /// すべての仕事の後始末が済むのを、`limit` まで待つ。
    #[must_use]
    pub fn wait(&self, limit: Instant) -> bool {
        self.0.iter().all(|entry| entry.control.wait(limit))
    }
}
