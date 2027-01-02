//! 1 つの会話の状態。始めることと終えることは、必ずここを通る。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ::agent::{Choice, Entry, Event, Knob, Later, Opening, Past, Rest, Speaker, State, Talk, sign_in_line};
use document::Drawings;

use super::compose::Added;
use super::intake::{plain, title_of};
use super::launch::Launch;
use super::notice::Status;
use super::{NOT_RUNNING, mention};
use crate::commands::history::Sent;
use crate::commands::preview::looks::Looks;
use crate::event::Request;
use crate::model::buffer::BufferId;

const FORGOTTEN: &str = "This is a new conversation. The agent does not remember what was said before.";

/// エージェントとの会話 1 つ。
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
    /// 依頼に名前を足したときのフォルダ。始める前に決め直すと、その名前が別のファイルを指す。その名前が依頼に残っていなければ、意味が無い。
    pub(super) named_in: Option<PathBuf>,
    /// 起こすのに時間が掛かっていると伝える時を待っている。
    pub(super) slow: Option<Request>,
    /// 相手の付けた題。見せる形。
    pub(super) title: String,
    /// 続きから起こすためのもの。まだ 1 度も開いていなければ `None`。
    kept: Option<Kept>,
    /// 見せていたときに、設定で選んであったエージェント。今の設定と違うなら、この会話のために選び直した。
    pub(super) chosen: String,
    /// 最後に見せた順。送れるのは、見せているものだけ。
    pub(super) used: u64,
    /// ほかの会話のために休ませた。落ちたのではない。
    pub(super) is_paused: bool,
    /// 依頼に足したファイル。
    pub(super) added: Vec<Added>,
    /// 待たせている依頼と、それに名前を足したファイル。別々のときに書くので、同じ名前が別のファイルのことがある。
    pub(super) waiting: Vec<(u64, Vec<Added>)>,
    /// `@` で選べるファイル。
    pub(super) files: mention::Files,
    /// 相手の教えた、`/` で選べるコマンド。
    pub(super) commands: Vec<Choice>,
}

/// 同じ会話を、もう 1 度開くためのもの。
#[derive(Clone, Debug)]
struct Kept {
    id: String,
    /// 話せていたときの設定。起こし直した相手は、標準の値から始める。
    knobs: Vec<Knob>,
    /// 相手の記録に残っている。記録は、初めの依頼で作られる。
    is_recorded: bool,
    /// 前の話が、もう見えている。
    is_shown: bool,
    later: Later,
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
            chosen: name.clone(),
            used: 0,
            is_paused: false,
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
            slow: None,
            title: String::new(),
            kept: None,
            added: Vec::new(),
            waiting: Vec::new(),
            files: mention::Files::default(),
            commands: Vec::new(),
        }
    }

    /// 使う人が見分けるための言葉。相手が題を付けていなければ、初めの依頼。
    pub(super) fn label(&self) -> String {
        let asked = self.talk.entries().find_map(|entry| match entry {
            Entry::Said { who: Speaker::User, text, .. } => Some(title_of(text)),
            _ => None,
        });
        let title = Some(self.title.clone()).filter(|title| !title.is_empty());
        title.or(asked).filter(|label| !label.is_empty()).unwrap_or_else(|| "(no title)".into())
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

    /// 起こすのに Node.js が要る。
    pub(super) fn uses_npx(&self) -> bool {
        self.launch.as_ref().is_some_and(|launch| launch.connection.about().starts_with("npx "))
    }

    /// この返事は、今の相手からのもの。
    pub(super) fn is_of(&self, request: Request) -> bool {
        self.request == Some(request)
    }

    /// まだ何も話していない。
    pub(super) fn is_fresh(&self) -> bool {
        self.talk.entries().next().is_none()
    }

    /// 起こしたことのあるフォルダ。
    pub(super) fn dir(&self) -> Option<&Path> {
        self.launch.as_ref().map(|launch| &*launch.dir)
    }

    /// 話していたものを捨てる。`past` なら、次に起こすときは、その続きを開く。
    pub(super) fn clear(&mut self, launch: Launch, past: Option<&Past>) {
        self.talk = Talk::default();
        self.title = past.map(|past| title_of(&past.title)).unwrap_or_default();
        self.kept = past.map(|past| Kept {
            id: past.id.clone(),
            knobs: Vec::new(),
            is_recorded: true,
            is_shown: false,
            // 一覧から選んだもの
            later: Later::Listed,
        });
        self.launch = Some(launch);
        (self.drawings, self.files) = Default::default();
    }

    /// 相手が `id` と呼ぶ、`launch` で起こした会話か。
    pub(super) fn is_about(&self, id: &str, launch: &Launch) -> bool {
        self.launch.as_ref() == Some(launch) && self.kept.as_ref().is_some_and(|kept| kept.id == id)
    }

    /// 同じ会話が 2 つあると、同じ記録に 2 つの相手が書く。
    pub(super) fn is_same(&self, other: &Self) -> bool {
        self.launch
            .as_ref()
            .zip(self.kept.as_ref())
            .is_some_and(|(launch, kept)| other.is_about(&kept.id, launch))
    }

    /// 前の話を読み込む途中で、相手が終わった。見えているのは、その一部だけ。
    pub(super) fn is_half_read(&self) -> bool {
        !self.is_running() && self.kept.as_ref().is_some_and(|kept| !kept.is_shown)
    }

    /// 相手の記録にある話の続き。
    pub(super) fn goes_on(&self) -> bool {
        self.kept.as_ref().is_some_and(|kept| kept.is_recorded)
    }

    /// 相手が終わった後で、続きから起こせる。記録は、初めの依頼で作られる。
    pub(super) fn can_go_on_later(&self) -> bool {
        self.kept.as_ref().is_some_and(|kept| kept.is_recorded && kept.later >= Later::ById)
    }

    /// 閉じても、過去の会話の一覧から選んで開ける。
    pub(super) fn is_listed_later(&self) -> bool {
        self.kept.as_ref().is_some_and(|kept| kept.is_recorded && kept.later == Later::Listed)
    }

    /// `launch` で起こすなら、どう始めるか。相手かフォルダが替われば、続きではない。
    pub(super) fn opening(&self, launch: &Launch) -> Opening {
        let Some(kept) = self.kept.as_ref().filter(|_| self.launch.as_ref() == Some(launch)) else {
            return Opening::default();
        };
        let knobs = kept.knobs.clone();
        if !kept.is_recorded {
            return Opening::New { knobs };
        }
        Opening::Again { id: kept.id.clone(), replays: !kept.is_shown, knobs }
    }

    /// `opening` で起こした。
    pub(super) fn begin(&mut self, request: Request, launch: Launch, folder: String, opening: &Opening) {
        if matches!(opening, Opening::New { .. }) {
            // 開き終わる前に落ちても、戻す設定は忘れない
            self.kept.take_if(|_| self.launch.as_ref() != Some(&launch));
            self.title.clear();
            if self.talk.has_words() {
                self.talk.note(FORGOTTEN);
            }
        }
        (self.request, self.version) = (Some(request), self.version + 1);
        (self.name, self.talk.root) = (launch.name.clone(), launch.dir.clone());
        self.talk.start(matches!(opening, Opening::Again { replays: true, .. }));
        self.talk.sign_in_line = sign_in_line(&launch.connection);
        (self.ending, self.news, self.told_asking) = (None, None, false);
        self.is_paused = false;
        self.launch = Some(launch);
        self.talk.folder = folder;
    }

    /// 依頼を送った。相手の記録に残る。
    pub(super) fn asked(&mut self, text: String) {
        self.version += 1;
        self.talk.asked(text);
        self.kept.iter_mut().for_each(|kept| kept.is_recorded = true);
        // 誤りは、見るまで残す
        self.ending.take_if(|ending| *ending == Status::Done);
    }

    /// 相手から届いたことを取り込む。待たせた依頼を送ってはいけなくなったら真。
    pub(super) fn take(&mut self, event: Event) -> bool {
        let mut is_held = false;
        match plain(event, &self.talk.root) {
            Event::Opened { id, remembers, holds, later } => {
                let before = self.kept.take();
                self.talk.take(Event::Opened { id: id.clone(), remembers, holds: None, later });
                is_held = holds.is_some();
                holds.into_iter().for_each(|why| self.talk.note(why));
                if before.as_ref().is_some_and(|kept| kept.is_recorded) && !remembers {
                    self.title.clear();
                    self.talk.note(FORGOTTEN);
                }
                let knobs = before.map(|kept| kept.knobs).unwrap_or_default();
                self.kept = Some(Kept { id, knobs, is_recorded: remembers, is_shown: true, later });
            }
            Event::Titled(title) => self.title = title_of(&title),
            Event::Commands(all) => self.commands = mention::usable(all),
            event => {
                let has_knobs = matches!(event, Event::Ready | Event::Knobs(_));
                match &event {
                    Event::Rested(Rest::Finished) => self.ended(Status::Done),
                    // 待たせた依頼は、これが済んだつもりで書いたもの
                    Event::Rested(Rest::CutShort(_)) => {
                        self.ended(Status::Failed);
                        is_held = true;
                    }
                    // 自分でやめたことは、知らせるまでもない
                    _ => {}
                }
                self.talk.take(event);
                // 話せるようになる前のものは、戻し終わっていない標準の値
                let is_ready = !matches!(self.talk.state, State::Starting | State::SigningIn | State::Over);
                if let Some(kept) = self.kept.as_mut().filter(|_| has_knobs && is_ready) {
                    kept.knobs.clone_from(&self.talk.knobs);
                }
            }
        }
        is_held
    }

    /// 起きるのを待っていて、遅いと伝える時計が `slow`。
    pub(super) fn waits_to_start(&self, slow: Request) -> bool {
        self.slow == Some(slow) && self.talk.state == State::Starting
    }

    /// もう話せない。やめるときも、相手が自分から終わったときも、片付けはここだけ。返すのは、話していた仕事。
    pub(super) fn finish(&mut self) -> Option<Request> {
        self.version += 1;
        self.talk.end();
        self.commands.clear();
        // 問いの番号は相手ごとに付くので、次の相手の問いを、読んだことにしない
        self.read = None;
        self.request.take()
    }
}
