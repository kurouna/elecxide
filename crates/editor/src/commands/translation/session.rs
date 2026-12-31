//! 翻訳を頼み、届いた訳文を見せるか、入れ替える。
//!
//! エンジンを受け持つ仕事は、翻訳が終わっても残り、次に使う。1 度に訳すのは 1 つ。

use ::translate::{Event, Job, Order as Wish, Report, Translation};
use constants::translate::RESENDS;
use text::normalize_newlines;

use crate::commands::answer::Place;
use crate::display;
use crate::editor::Editor;
use crate::event::{Effect, Order, Reply, Request, Task};
use crate::outside::host::Host;
use crate::outside::jobs::Answer;

const OUTPUT: &str = "*Translation*";
const WAITING: &str = "Translating";

#[derive(Debug, Default)]
pub(crate) struct Translator {
    /// エンジンを受け持つ仕事。動いていなければ `None`。
    request: Option<Request>,
    /// 最後に頼んだ翻訳の番号。
    last: u64,
    run: Option<Run>,
}

/// 訳しているもの。
#[derive(Debug)]
struct Run {
    job: Job,
    /// 訳文と入れ替える所。無ければ、訳文を見せる。
    place: Option<Place>,
    /// 引き受けたと分かった。
    is_heard: bool,
    /// 引き受けられないまま終わり、頼み直した回数。
    resends: usize,
    /// まだ見せていない、訳文の前の空白。
    blank: String,
    /// 訳文を見せ始めた。
    is_shown: bool,
}

impl Editor {
    pub(super) fn is_translating(&self) -> bool {
        self.features.translator.run.is_some()
    }

    /// 訳し始める。前の翻訳は、やめる。
    pub(super) fn translate(&mut self, job: Job, place: Option<Place>) {
        let translator = &mut self.features.translator;
        translator.last += 1;
        translator.run =
            Some(Run { job, place, is_heard: false, resends: 0, blank: String::new(), is_shown: false });
        self.send_translation();
    }

    fn send_translation(&mut self) {
        let request = match self.features.translator.request {
            Some(request) => request,
            None => self.start(Task::Translator, None, |e, answer, host| e.translator_answered(answer, host)),
        };
        let translator = &mut self.features.translator;
        translator.request = Some(request);
        let Some(run) = &translator.run else { return };
        let wish = Wish::Translate(translator.last, run.job.clone());
        self.effects.push(Effect::Tell(request, Order::Translation(wish)));
        self.set_quit(request, Some(Self::quit_translating));
        self.end_waiting(request);
        self.begin_waiting(request, WAITING.into());
    }

    /// 翻訳だけをやめる。エンジンは残るので、次はすぐ始まる。
    fn quit_translating(&mut self, request: Request) {
        let wish = Wish::Cancel(self.features.translator.last);
        self.effects.push(Effect::Tell(request, Order::Translation(wish)));
        self.take_translation();
    }

    /// 訳していたものを外す。
    fn take_translation(&mut self) -> Option<Run> {
        if let Some(request) = self.features.translator.request {
            self.set_quit(request, None);
            self.end_waiting(request);
        }
        self.features.translator.run.take()
    }

    /// エンジンを止める。動いていなければ `false`。
    pub(super) fn stop_translator(&mut self) -> bool {
        self.take_translation();
        let request = self.features.translator.request.take();
        request.inspect(|request| self.cancel(*request)).is_some()
    }

    fn translator_answered(&mut self, answer: Answer, host: &mut dyn Host) {
        match answer.reply {
            Reply::Translation(reports) => reports.into_iter().for_each(|r| self.hear_translation(r, host)),
            Reply::Ended(how) => {
                let run = self.take_translation();
                self.features.translator.request = None;
                match (run, how) {
                    // 使われないので終わるのと、頼むのが、すれ違った
                    (Some(run), Ok(())) if !run.is_heard && run.resends < RESENDS => {
                        self.features.translator.run = Some(Run { resends: run.resends + 1, ..run });
                        self.send_translation();
                    }
                    (Some(_), how) => self.echo(how.err().unwrap_or("The translation engine ended".into())),
                    (None, _) => {}
                }
            }
            _ => {}
        }
    }

    fn hear_translation(&mut self, report: Report, host: &mut dyn Host) {
        let Translator { request: Some(request), last, run: Some(run) } = &mut self.features.translator
        else {
            return;
        };
        // やめたものの知らせが、後から届くことがある
        if report.job != *last {
            return;
        }
        run.is_heard = true;
        let request = *request;
        match report.event {
            Event::Starting => {
                self.update_waiting(request, "Starting the translation engine", String::new());
            }
            Event::Progress { done, total } => {
                let blocks = if total > 1 { format!("{done}/{total} blocks") } else { String::new() };
                self.update_waiting(request, WAITING, blocks);
            }
            Event::Text(_) if run.place.is_some() => {}
            // 終わりの空白は続きと一緒に届くので、CRLF が 2 つに分かれて来ることは無い
            Event::Text(text) => self.stream(&normalize_newlines(text), host),
            Event::Finished(result) => {
                let Some(run) = self.take_translation() else { return };
                let told = result.map(|done| self.finish_translation(run, &done));
                self.echo(told.unwrap_or_else(|reason| reason));
            }
        }
    }

    /// 訳文の続きを見せる。使えないと分かったときに空のバッファを残さないよう、文字が届いてから開く。
    fn stream(&mut self, text: &str, host: &mut dyn Host) {
        let Some(run) = &mut self.features.translator.run else { return };
        if !run.is_shown {
            run.blank += text;
            if run.blank.trim().is_empty() {
                return;
            }
            run.is_shown = true;
            let text = std::mem::take(&mut run.blank);
            let id = self.show_output(OUTPUT, "Text", text);
            // 終わりに居るカーソルは、続きに付いて行く
            let end = self.buffers[id].text().len();
            let windows = self.windows.place_cursors(id, &self.buffers[id], end);
            return self.display.reveals.extend(windows);
        }
        // 消されていれば、終わったときに見せる
        let Some(id) = self.output(OUTPUT) else { return };
        let end = self.buffers[id].text().len();
        // カーソルが見えている所だけ、見え続けるようにする。ホイールで読み返している所は、動かさない
        let mut windows = self.windows.ids();
        windows.retain(|window| {
            self.windows.view(*window).is_some_and(|v| v.buffer == id)
                && (self.display.reveals.contains(window)
                    || self.with_rows(*window, host, |rows, view| display::is_cursor_visible(rows, view))
                        == Some(true))
        });
        if let Some(buffer) = self.buffers.get_mut(id) {
            buffer.write_as_owner(&[(end..end, text)]);
        }
        self.display.reveals.extend(windows);
    }

    /// 訳文を置くべき所に置き、伝えることを返す。
    fn finish_translation(&mut self, run: Run, done: &Translation) -> String {
        if let Some(place) = &run.place {
            return match self.fill_in(place, &done.text) {
                Ok(()) => done.summary(run.job.target),
                Err(reason) => {
                    // 待って得た訳を捨てない
                    self.show_output(OUTPUT, "Text", done.text.clone());
                    format!("{reason}: translation shown in {OUTPUT}")
                }
            };
        }
        match self.output(OUTPUT).filter(|_| run.is_shown).and_then(|id| self.buffers.get_mut(id)) {
            // 流したものと違う所だけを直す。読んでいる所も、開いてあるペインも変えない
            Some(buffer) => {
                let whole = normalize_newlines(done.text.clone());
                let changes = buffer.text().difference(&whole);
                let edits: Vec<_> = changes.iter().map(|c| (c.old.clone(), &whole[c.new.clone()])).collect();
                if !edits.is_empty() {
                    buffer.write_as_owner(&edits);
                }
            }
            None => _ = self.show_output(OUTPUT, "Text", done.text.clone()),
        }
        done.summary(run.job.target)
    }
}
