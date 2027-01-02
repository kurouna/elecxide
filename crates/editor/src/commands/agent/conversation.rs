//! 1 つの会話の状態。始めることと終えることは、必ずここを通る。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ::agent::{State, Talk, sign_in_line};
use document::Drawings;

use super::NOT_RUNNING;
use super::launch::Launch;
use super::notice::Status;
use crate::commands::history::Sent;
use crate::commands::preview::looks::Looks;
use crate::event::Request;
use crate::model::buffer::BufferId;

/// サイドバーに出すエージェントとの会話。1 度に 1 つ。
#[derive(Debug)]
pub(in crate::commands) struct Conversation {
    /// 会話を見せるバッファと、依頼を書くバッファ。
    pub(super) shown: BufferId,
    pub(super) composer: BufferId,
    pub(super) name: String,
    pub(super) talk: Talk,
    /// `talk` が変わるたびに増える。
    pub(super) version: u64,
    /// 動いていなければ `None`。
    request: Option<Request>,
    pub(super) sent: Sent,
    /// 保存してから送る、待たせている依頼の番号と、保存を頼んだときの、書けなかった保存の数。
    pub(super) saves: Vec<(u64, u64)>,
    /// 今見せている会話の版と、その見た目。
    pub(super) drawn: Option<(u64, Looks)>,
    pub(super) drawing: Option<Drawing>,
    /// 今見せている会話。
    pub(super) seen: Talk,
    /// キーで答えようとして、始まりから見せた問いと、そのときの会話。1 画面に収まらない問いは、始まりを見せてからでないと答えられない。
    pub(super) read: Option<(u64, Talk)>,
    pub(super) drawings: Arc<Drawings>,
    /// まだ見ていない終わり方。
    pub(super) ending: Option<Status>,
    /// 終わったことを、まだ知らせていない。
    pub(super) news: Option<Status>,
    /// 問いが来ていることを、もう知らせたか。
    pub(super) told_asking: bool,
    /// 今の相手を起こしたときのもの。
    pub(super) launch: Option<Launch>,
    /// 始める前に、依頼に名前を足したときのフォルダ。後で決め直すと、その名前が別のファイルを指す。
    pub(super) named_in: Option<PathBuf>,
    /// 依頼に足したファイルと、書いた名前。
    pub(super) added: Vec<(BufferId, String)>,
}

/// 裏で並べている会話。
#[derive(Debug)]
pub(super) struct Drawing {
    pub version: u64,
    pub looks: Looks,
    pub talk: Talk,
}

/// 話の通じる相手。会話を書き換える前に手に入れる。書き換えた後に、伝えられないと分かることが無い。
#[derive(Clone, Copy)]
pub(super) struct Line(Request);

impl Line {
    pub fn request(self) -> Request {
        self.0
    }
}

impl Conversation {
    pub(super) fn new(name: String, [shown, composer]: [BufferId; 2]) -> Self {
        let mut talk = Talk::default();
        talk.end();
        Self {
            shown,
            composer,
            name,
            talk,
            version: 0,
            request: None,
            sent: Sent::default(),
            saves: Vec::new(),
            drawn: None,
            drawing: None,
            seen: Talk::default(),
            read: None,
            drawings: Arc::default(),
            ending: None,
            news: None,
            told_asking: false,
            launch: None,
            named_in: None,
            added: Vec::new(),
        }
    }

    pub(super) fn line(&self) -> Result<Line, String> {
        self.request.map(Line).ok_or_else(|| NOT_RUNNING.into())
    }

    pub(in crate::commands) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn is_running(&self) -> bool {
        self.request.is_some()
    }

    /// この返事は、今の相手からのもの。
    pub(super) fn is_of(&self, request: Request) -> bool {
        self.request == Some(request)
    }

    /// まだ何も話していない。
    pub(super) fn is_fresh(&self) -> bool {
        self.talk.entries().next().is_none()
    }

    /// 次に選び直すまで留めるフォルダ。まだ決まっていなければ `None`。
    pub(super) fn dir(&self) -> Option<&Path> {
        self.launch.as_ref().map(|launch| &launch.dir).or(self.named_in.as_ref()).map(PathBuf::as_path)
    }

    /// 起こした。話の続きなら、相手は前の話を覚えていない。
    pub(super) fn begin(&mut self, request: Request, launch: Launch, folder: String) {
        let is_fresh = self.is_fresh();
        (self.request, self.version) = (Some(request), self.version + 1);
        (self.name, self.talk.root) = (launch.name.clone(), launch.dir.clone());
        (self.talk.state, self.talk.sign_in_line) = (State::Starting, sign_in_line(&launch.connection));
        (self.ending, self.news, self.launch) = (None, None, Some(launch));
        self.talk.folder = folder;
        if !is_fresh {
            self.talk.note("Started again. The agent does not remember what was said above.");
        }
    }

    /// もう話せない。やめるときも、相手が自分から終わったときも、片付けはここだけ。返すのは、話していた仕事。
    pub(super) fn finish(&mut self) -> Option<Request> {
        self.version += 1;
        self.talk.end();
        self.request.take()
    }
}
