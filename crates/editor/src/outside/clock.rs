//! モードラインの日時。見せる間だけ、見た目が変わる時に進める。

use std::time::Duration;

use transform::format_datetime;

use crate::editor::Editor;
use crate::event::Request;
use crate::outside::host::Host;

#[derive(Debug, Default)]
pub(crate) struct Clock {
    pub shown: Option<String>,
    /// 今の書式と、次に進める約束。
    running: Option<(String, Request)>,
}

/// 変わるのは 1 分ごとか。`[...]` の中は、そのまま出る文字なので数えない。
fn shows_seconds(format: &str) -> bool {
    let mut is_literal = false;
    format.chars().any(|c| {
        is_literal = if is_literal { c != ']' } else { c == '[' };
        c == 's' && !is_literal
    })
}

impl Editor {
    /// 時計を設定に合わせる。
    pub(crate) fn keep_clock(&mut self, host: &mut dyn Host) {
        let settings = self.settings();
        let format = settings.show_datetime.then(|| settings.datetime_format.clone());
        if self.clock.running.as_ref().map(|(f, _)| f) == format.as_ref() {
            return;
        }
        if let Some((_, request)) = self.clock.running.take() {
            self.cancel(request);
        }
        self.clock.shown = None;
        let Some(format) = format else { return };
        let now = host.now();
        self.clock.shown = Some(format_datetime(&now, &format));
        // 表示の変わり目まで。1 秒ずつ待つと、遅れがたまって 1 秒飛ぶ
        let seconds = if shows_seconds(&format) { 1 } else { 60 - u64::from(now.second.min(59)) };
        let wait = Duration::from_secs(seconds) - Duration::from_millis(now.millisecond.min(999).into());
        let request = self.wait(wait, |e, _, host| {
            e.clock.running = None;
            e.keep_clock(host);
        });
        self.clock.running = Some((format, request));
    }
}
