//! 裏の仕事と、その返事の受け口。
//!
//! 頼んだ側が受け口を渡すので、ここも `Editor` も、何の仕事かを知らない。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use crate::editor::Editor;
use crate::event::{Effect, FileDialog, Reply, Request, SaveRequest, Task};
use crate::model::buffer::BufferId;
use crate::outside::host::Host;

pub(crate) struct Answer {
    pub request: Request,
    /// 仕事の持ち主。
    pub owner: Option<BufferId>,
    pub reply: Reply,
    /// この後に返事は無い。
    pub is_last: bool,
}

pub(crate) type Receiver = fn(&mut Editor, Answer, &mut dyn Host);

/// 時計を待つ用が、まだあるか。
type Needed = fn(&Editor, Request) -> bool;

/// 使う人が `C-g` を押したときにすること。仕事をやめるかも、ここで決める。
pub(crate) type Quit = fn(&mut Editor, Request);

#[derive(Debug)]
struct Job {
    /// 結果を受け取るバッファ。消えたら仕事もやめる。
    owner: Option<BufferId>,
    /// 仕事の元になる、別のバッファ。これが消えても、仕事をやめる。
    source: Option<BufferId>,
    receiver: Receiver,
    /// 使う人が終わるのを待っている仕事だけが持つ。
    quit: Option<Quit>,
    /// 途中で終えると、頼んだものが黙って無くなる仕事だけが持つ。終えるのを待つ間に伝えること。
    holds: Option<&'static str>,
    /// 返事が画面を組み替える仕事。変換している間は、受け取るのを待つ。
    takes_screen: bool,
    /// 用が無くなることのある時計だけが持つ。
    is_needed: Option<Needed>,
}

impl Job {
    fn new(owner: Option<BufferId>, receiver: Receiver) -> Self {
        Self { owner, source: None, receiver, quit: None, holds: None, takes_screen: false, is_needed: None }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Jobs {
    last: u64,
    running: BTreeMap<Request, Job>,
    /// バッファのために裏で読んでいるファイル。終わったものも残る。
    loading: BTreeMap<BufferId, Request>,
    /// 変換が終わるのを待っている返事。来た順。
    waiting: Vec<(Request, Reply, bool)>,
    /// 待たせた返事を受け取る時を知らせるもの。
    release: Option<Request>,
}

impl Jobs {
    pub fn is_running(&self, request: Request) -> bool {
        self.running.contains_key(&request)
    }
}

impl Editor {
    pub(crate) fn request(&mut self) -> Request {
        self.jobs.last += 1;
        Request(self.jobs.last)
    }

    /// 仕事を頼む。返事は、最後の 1 つまで `receiver` に届く。
    pub(crate) fn start(&mut self, task: Task, owner: Option<BufferId>, receiver: Receiver) -> Request {
        let request = self.request();
        self.jobs.running.insert(request, Job::new(owner, receiver));
        self.effects.push(Effect::Start(request, task));
        request
    }

    /// `source` の内容から、`owner` に見せるものを作る仕事を頼む。どちらが消えてもやめる。
    pub(crate) fn start_from(
        &mut self,
        source: BufferId,
        task: Task,
        owner: BufferId,
        receiver: Receiver,
    ) -> Request {
        let request = self.start(task, Some(owner), receiver);
        self.jobs.running.entry(request).and_modify(|job| job.source = Some(source));
        request
    }

    /// 使う人が終わるのを待つ仕事を頼む。`C-g` で `quit` が呼ばれる。
    pub(crate) fn start_awaited(&mut self, task: Task, receiver: Receiver, quit: Quit) -> Request {
        let request = self.start(task, None, receiver);
        self.set_quit(request, Some(quit));
        request
    }

    /// 続いている仕事を、使う人が待ち始めたか、待ち終えた。
    pub(crate) fn set_quit(&mut self, request: Request, quit: Option<Quit>) {
        self.jobs.running.entry(request).and_modify(|job| job.quit = quit);
    }

    /// この仕事が終わるまで、エディタを終えない。待つ間は `why` を伝える。
    pub(crate) fn hold_quit(&mut self, request: Request, why: &'static str) {
        self.jobs.running.entry(request).and_modify(|job| job.holds = Some(why));
    }

    /// 返事を受けると画面が替わる。変換している途中なら、終わってからにする。
    pub(crate) fn waits_for_conversion(&mut self, request: Request) {
        self.jobs.running.entry(request).and_modify(|job| job.takes_screen = true);
    }

    fn is_composing(&self) -> bool {
        !self.keyboard.preedit.text.is_empty()
    }

    /// 変換が終わっていれば、待たせていた返事を受け取る手はずを整える。
    ///
    /// すぐには受け取らない。確定した文字や、確定させた打鍵とクリックは、変換中の文字が消えた後に届く。元の画面で受けさせる。
    pub(crate) fn release_waiting(&mut self) {
        let is_coming = self.jobs.release.is_some_and(|request| self.jobs.is_running(request));
        if self.jobs.waiting.is_empty() || self.is_composing() || is_coming {
            return;
        }
        self.jobs.release = Some(self.wait(Duration::ZERO, |e, _, host| {
            // また変換を始めていれば、次に終わるまで待つ
            if !e.is_composing() {
                for (request, reply, done) in std::mem::take(&mut e.jobs.waiting) {
                    e.answered(request, reply, done, host);
                }
            }
        }));
    }

    /// ごみ箱へ移す。頼まれたものを残したまま終えない。
    pub(crate) fn move_to_trash(&mut self, path: PathBuf, receiver: Receiver) {
        let request = self.start(Task::Trash(path), None, receiver);
        self.hold_quit(request, "Waiting for the trash…");
    }

    /// 終えるのを待つわけ。待たなくてよければ `None`。
    pub(crate) fn holds_quit(&self) -> Option<&'static str> {
        self.jobs.running.values().find_map(|job| job.holds)
    }

    pub(crate) fn is_running(&self, request: Request) -> bool {
        self.jobs.running.contains_key(&request)
    }

    /// 使う人が、何かの終わるのを待っている。
    pub(crate) fn is_awaited(&self) -> bool {
        self.jobs.running.values().any(|job| job.quit.is_some())
    }

    /// 使う人が待っているものをすべてやめる。無ければ `false`。
    pub(crate) fn quit_awaited(&mut self) -> bool {
        let awaited = self.jobs.running.iter().filter_map(|(request, job)| Some((*request, job.quit?)));
        let awaited: Vec<_> = awaited.collect();
        for (request, quit) in &awaited {
            quit(self, *request);
        }
        !awaited.is_empty()
    }

    /// `owner` のバッファが消えたら、仕事をやめる。
    pub(crate) fn belongs_to(&mut self, request: Request, owner: BufferId) {
        self.jobs.running.entry(request).and_modify(|job| job.owner = Some(owner));
    }

    /// バッファのファイルを裏で読む。読んでいる途中なら、重ねては頼まない。
    pub(crate) fn load(&mut self, id: BufferId, path: PathBuf, receiver: Receiver) -> Option<Request> {
        self.read_for(id, Task::Load { path }, receiver)
    }

    /// バッファのためにファイルを読む仕事を頼む。
    pub(crate) fn read_for(&mut self, id: BufferId, task: Task, receiver: Receiver) -> Option<Request> {
        if self.is_loading(id) {
            return None;
        }
        let request = self.start(task, Some(id), receiver);
        self.jobs.loading.insert(id, request);
        Some(request)
    }

    /// 裏で読んでいれば、やめる。
    pub(crate) fn stop_loading(&mut self, id: BufferId) {
        if let Some(request) = self.jobs.loading.remove(&id) {
            self.cancel(request);
        }
    }

    pub(crate) fn is_loading(&self, id: BufferId) -> bool {
        self.jobs.loading.get(&id).is_some_and(|request| self.jobs.is_running(*request))
    }

    /// `after` だけ経ったら `receiver` を呼ぶ。
    pub(crate) fn wait(&mut self, after: Duration, receiver: Receiver) -> Request {
        let request = self.request();
        self.jobs.running.insert(request, Job::new(None, receiver));
        self.effects.push(Effect::Timer { request, after });
        request
    }

    /// `is_needed` の間だけ待つ。用が無くなる道 (閉じた、やめた、届いた) はいくつもあるので、それぞれでやめさせず、`settle` がまとめて見る。
    pub(crate) fn wait_while(&mut self, is_needed: Needed, after: Duration, receiver: Receiver) -> Request {
        let request = self.wait(after, receiver);
        self.jobs.running.entry(request).and_modify(|job| job.is_needed = Some(is_needed));
        request
    }

    /// 用の無くなった時計を止める。止めないと、何も変わらないのに起こされる。
    pub(crate) fn drop_unneeded_waits(&mut self) {
        let is_over = |(request, job): (&Request, &Job)| {
            job.is_needed.is_some_and(|is_needed| !is_needed(self, *request)).then_some(*request)
        };
        let over: Vec<_> = self.jobs.running.iter().filter_map(is_over).collect();
        over.into_iter().for_each(|request| self.cancel(request));
    }

    /// どのバッファのものでもないファイルを書く。返事は `Reply::Saved`。
    pub(crate) fn write(&mut self, save: SaveRequest, receiver: Receiver) -> Request {
        let request = self.request();
        self.jobs.running.insert(request, Job::new(None, receiver));
        self.effects.push(Effect::Save(request, save));
        request
    }

    /// OS の画面でファイルを選んでもらう。頼んだバッファが消えても、答えは届く。
    pub(crate) fn choose(&mut self, choice: FileDialog, receiver: Receiver) -> Request {
        let request = self.request();
        self.jobs.running.insert(request, Job::new(None, receiver));
        self.effects.push(Effect::Choose(request, choice));
        request
    }

    /// やめる。この後の返事は届かず、待っているとも、もう伝えない。途中までの結果も要るなら、`Effect::Cancel` だけを送って最後の返事を待つ。
    pub(crate) fn cancel(&mut self, request: Request) {
        if self.jobs.running.remove(&request).is_some() {
            self.effects.push(Effect::Cancel(request));
            self.end_waiting(request);
        }
    }

    pub(crate) fn cancel_jobs_of(&mut self, buffer: BufferId) {
        let jobs =
            self.jobs.running.iter().filter(|(_, job)| [job.owner, job.source].contains(&Some(buffer)));
        for request in jobs.map(|(request, _)| *request).collect::<Vec<_>>() {
            self.cancel(request);
        }
        self.jobs.loading.remove(&buffer);
    }

    pub(crate) fn answered(&mut self, request: Request, reply: Reply, done: bool, host: &mut dyn Host) {
        let Some(&Job { owner, receiver, takes_screen, is_needed, .. }) = self.jobs.running.get(&request)
        else {
            return;
        };
        if is_needed.is_some_and(|is_needed| !is_needed(self, request)) {
            return self.cancel(request);
        }
        if takes_screen && self.is_composing() {
            return self.jobs.waiting.push((request, reply, done));
        }
        if done {
            self.jobs.running.remove(&request);
        }
        receiver(self, Answer { request, owner, reply, is_last: done }, host);
    }
}
