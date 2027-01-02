//! 会話の今の様子。届いたことを順に取り込む。

use std::collections::{BTreeSet, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use document::Block;

use crate::{
    Choice, Event, Knob, Place, Question, Rest, Speaker, Step, ToolChange, ToolContent, ToolKind, ToolState,
};

/// 1 つの会話。描くために裏へ渡せるよう、写すのは軽い。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    /// 仕事をするフォルダ。中のファイルは、ここからの名前で見せる。
    pub root: PathBuf,
    pub(crate) entries: Vec<Arc<Item>>,
    /// 標準と違う見せ方にした所。
    folds: BTreeSet<usize>,
    pub plan: Vec<Step>,
    pub knobs: Vec<Knob>,
    /// 使った量と、使える量。
    pub usage: Option<(u64, u64)>,
    /// サインインの方法。空のまま待っていれば、手元の端末でしてもらう。
    pub sign_in: Vec<Choice>,
    /// 仕事をするフォルダの、人に見せる形。
    pub folder: String,
    /// 同じフォルダで、別の会話も働ける。
    pub shares_folder: bool,
    /// サインインの要るわけ。相手の書いたもの。
    pub sign_in_reason: String,
    /// 手元の端末で打つ行。分からなければ `None`。
    pub sign_in_line: Option<&'static str>,
    /// 仕事が終わったら送る依頼。
    queue: VecDeque<Queued>,
    /// 最後に待たせた依頼の番号。
    last_queued: u64,
    pub state: State,
    /// 起こすのに時間が掛かっている。
    pub is_slow: bool,
    /// 前に話したことを届けてもらっている間の、その始まり。開き終わるまで見せない。
    loading_from: Option<usize>,
    /// 今の相手と話し始めた所。
    partner_from: usize,
    /// 今の番の、依頼の次の項目。
    turn: Option<usize>,
    /// 答えを待っている問いの数。打つたびに尋ねられるので、会話を読み直さない。
    waiting: usize,
}

/// 待たせている依頼。並びは送るたびにずれるので、番号で指す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queued {
    pub id: u64,
    pub text: String,
}

/// 会話の 1 項目と、それを見せる形。届くたびに会話の全部を組み直さないよう、組んだものは取っておく。
#[derive(Debug)]
pub(crate) struct Item {
    pub entry: Entry,
    /// 開いた形と、畳んだ形。
    pub drawn: [OnceLock<Vec<Block>>; 2],
}

impl Item {
    fn new(entry: Entry) -> Arc<Self> {
        Arc::new(Self { entry, drawn: Default::default() })
    }

    /// 変える。裏に渡した写しがあれば、それから離れる。
    fn change(item: &mut Arc<Self>) -> &mut Entry {
        let item = Arc::make_mut(item);
        item.drawn = Default::default();
        &mut item.entry
    }
}

impl Clone for Item {
    /// 変えるために写すので、見せる形は写さない。
    fn clone(&self) -> Self {
        Self { entry: self.entry.clone(), drawn: Default::default() }
    }
}

impl PartialEq for Item {
    fn eq(&self, other: &Self) -> bool {
        self.entry == other.entry
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// 起こして、挨拶している。
    #[default]
    Starting,
    /// 使う人のサインインを待っている。
    SigningIn,
    Idle,
    Working,
    /// やめるよう頼んだが、まだ終わっていない。
    Stopping,
    /// もう話せない。
    Over,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Said {
        who: Speaker,
        message: Option<String>,
        text: String,
    },
    Tool(Tool),
    /// 編集器からの知らせ。
    Note(String),
    /// 番の間に、道具が変えたファイル。絶対パス。
    Edited(Vec<PathBuf>),
}

/// 道具の使用。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tool {
    pub id: String,
    pub title: String,
    pub kind: ToolKind,
    pub state: ToolState,
    pub command: Option<String>,
    pub input: Option<String>,
    pub places: Vec<Place>,
    pub content: Vec<ToolContent>,
    /// 答えを待っている問い。
    pub questions: Vec<Question>,
}

impl Tool {
    /// うまくいった道具が変えたファイル。動かしたものは、後の名前。コマンドが変えたものは分からない。
    fn edited(&self) -> Vec<&Path> {
        if self.state != ToolState::Done {
            return Vec::new();
        }
        let places = self.places.iter().map(|place| &*place.path);
        let changes = self.content.iter().filter_map(|content| match content {
            ToolContent::Change(change) if !change.is_same() => Some(&*change.path),
            _ => None,
        });
        match self.kind {
            ToolKind::Move => places.rev().take(1).collect(),
            ToolKind::Delete => places.collect(),
            // 前と同じ中身を書いたのなら、変えていない
            ToolKind::Edit if self.content.iter().all(|c| matches!(c, ToolContent::Text(_))) => {
                places.collect()
            }
            _ => changes.collect(),
        }
    }

    fn take(&mut self, change: ToolChange) {
        fn put<T>(to: &mut T, from: Option<T>) {
            from.into_iter().for_each(|from| *to = from);
        }
        put(&mut self.title, change.title);
        put(&mut self.kind, change.kind);
        put(&mut self.state, change.state);
        put(&mut self.command, change.command.map(Some));
        put(&mut self.input, change.input.map(Some));
        put(&mut self.places, change.places);
        put(&mut self.content, change.content);
    }
}

impl Talk {
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().map(|item| &item.entry)
    }

    /// 仕事の途中。
    pub fn is_busy(&self) -> bool {
        matches!(self.state, State::Working | State::Stopping)
    }

    /// 答えを待っている問い。会話に並ぶ順。
    pub fn questions(&self) -> impl Iterator<Item = &Question> {
        self.entries().flat_map(|entry| if let Entry::Tool(tool) = entry { &tool.questions[..] } else { &[] })
    }

    pub fn is_asking(&self) -> bool {
        self.waiting > 0
    }

    /// 問いと、それが何についてのものかが、`seen` のときと同じか。
    pub fn asks_as_in(&self, seen: &Self, question: u64) -> bool {
        let is_of = |item: &&Arc<Item>| matches!(&item.entry, Entry::Tool(tool) if tool.questions.iter().any(|q| q.id == question));
        let [now, before] = [self, seen].map(|talk| talk.entries.iter().find(is_of));
        now.is_some() && now == before
    }

    pub fn is_folded(&self, entry: usize) -> bool {
        !self.folds.contains(&entry)
    }

    pub fn fold(&mut self, entry: usize) {
        if !self.folds.remove(&entry) {
            self.folds.insert(entry);
        }
    }

    pub fn note(&mut self, text: impl Into<String>) {
        self.entries.push(Item::new(Entry::Note(text.into())));
    }

    /// 起こした。`replays` なら、前に話したことが届く。
    pub fn start(&mut self, replays: bool) {
        (self.state, self.is_slow) = (State::Starting, false);
        self.partner_from = self.entries.len();
        self.loading_from = replays.then_some(self.entries.len());
    }

    /// 前に話したことを届けてもらっている。
    pub fn is_loading(&self) -> bool {
        self.state == State::Starting && self.loading_from.is_some()
    }

    /// 見せてよい項目の数。
    pub(crate) fn shown(&self) -> usize {
        self.loading_from.filter(|_| self.is_loading()).unwrap_or(self.entries.len())
    }

    /// 届いた前の話を捨てる。途中までのものを、全部だと思わせない。
    fn forget_loaded(&mut self) {
        if let Some(from) = self.loading_from {
            self.entries.truncate(from);
            self.folds.retain(|entry| *entry < from);
        }
    }

    /// 使う人かエージェントが、何か話した。落ちたわけのような断りだけなら偽。
    pub fn has_words(&self) -> bool {
        self.entries().any(|entry| matches!(entry, Entry::Said { .. }))
    }

    /// 依頼を送った。
    pub fn asked(&mut self, text: String) {
        self.entries.push(Item::new(Entry::Said { who: Speaker::User, message: None, text }));
        self.turn = Some(self.entries.len());
        // 前の仕事の計画は、もう進まない
        self.plan.clear();
        self.state = State::Working;
    }

    /// 問いに答えた。無い問いなら `false`。
    pub fn answered(&mut self, question: u64, answer: &str) -> bool {
        let has = |tool: &Tool| {
            tool.questions.iter().any(|q| q.id == question && q.answers.iter().any(|a| a.id == answer))
        };
        let is_asked = self.tools().any(|tool| has(tool));
        if is_asked {
            self.withdraw(Some(question));
        }
        is_asked
    }

    /// やめるよう頼んだ。問いの答えは、もう待たれていない。
    pub fn stopping(&mut self) {
        self.withdraw(None);
        self.state = State::Stopping;
    }

    pub fn queue(&self) -> impl ExactSizeIterator<Item = &Queued> {
        self.queue.iter()
    }

    /// 手が空いたら送る。
    pub fn enqueue(&mut self, text: String) -> u64 {
        self.last_queued += 1;
        self.queue.push_back(Queued { id: self.last_queued, text });
        self.last_queued
    }

    /// 次に送るもの。
    pub fn dequeue(&mut self) -> Option<String> {
        self.queue.pop_front().map(|queued| queued.text)
    }

    /// 番号のものを取り戻す。もう送っていれば `None`。
    pub fn unqueue(&mut self, id: u64) -> Option<String> {
        let at = self.queue.iter().position(|queued| queued.id == id)?;
        self.queue.remove(at).map(|queued| queued.text)
    }

    /// 話せなくなった。待っていたものは、もう来ない。相手が教えたことも、もう当てはまらない。
    pub fn end(&mut self) {
        self.settle();
        self.list_edited();
        self.forget_loaded();
        self.loading_from = None;
        self.sign_in.clear();
        self.plan.clear();
        self.knobs.clear();
        self.usage = None;
        self.state = State::Over;
    }

    /// 書き換えると、裏へ渡した写しから離れる。触るのは、終わっていないものだけにする。
    fn tools(&mut self) -> impl Iterator<Item = &mut Tool> {
        let is_open = |item: &Arc<Item>| matches!(&item.entry, Entry::Tool(t) if !t.questions.is_empty() || matches!(t.state, ToolState::Waiting | ToolState::Running));
        self.entries.iter_mut().filter(move |entry| is_open(entry)).filter_map(|entry| {
            match Item::change(entry) {
                Entry::Tool(tool) => Some(tool),
                _ => None,
            }
        })
    }

    /// もう待たれていない問いを除く。`None` なら全部。
    fn withdraw(&mut self, question: Option<u64>) {
        let mut gone = 0;
        for tool in self.tools() {
            let before = tool.questions.len();
            tool.questions.retain(|q| question.is_some_and(|id| q.id != id));
            gone += before - tool.questions.len();
        }
        self.waiting -= gone;
    }

    /// 終わっていない道具は、もう動かない。
    fn settle(&mut self) {
        self.withdraw(None);
        // 2 つの項目に分かれたものは、後のほうにだけ、済んだことが届く
        let done = self.entries().skip(self.partner_from).filter_map(|entry| match entry {
            Entry::Tool(tool) if tool.state == ToolState::Done => Some(tool.id.clone()),
            _ => None,
        });
        let done: HashSet<_> = done.collect();
        for tool in self.tools() {
            if tool.state != ToolState::Done {
                tool.state = if done.contains(&tool.id) { ToolState::Done } else { ToolState::Failed };
            }
        }
    }

    /// 番が終わった。道具が変えたファイルを並べる。
    fn list_edited(&mut self) {
        let Some(from) = self.turn.take() else { return };
        let mut files: Vec<PathBuf> = Vec::new();
        for item in self.entries.iter().skip(from) {
            let Entry::Tool(tool) = &item.entry else { continue };
            for path in tool.edited() {
                let path = self.root.join(path);
                if !files.contains(&path) {
                    files.push(path);
                }
            }
        }
        if !files.is_empty() {
            self.entries.push(Item::new(Entry::Edited(files)));
        }
    }

    /// 番号の項目に並べた、変えたファイル。絶対パス。
    pub fn edited(&self, entry: usize) -> Option<&[PathBuf]> {
        match &self.entries.get(entry)?.entry {
            Entry::Edited(files) => Some(files),
            _ => None,
        }
    }

    /// 終わった後に届いたものは取り込まない。取り込むと、いない相手とまた話せるように見える。
    pub fn take(&mut self, event: Event) {
        if self.state == State::Over {
            return;
        }
        match event {
            Event::Opened { remembers, .. } => {
                // ここまでは前の話。その中の道具も計画も、もう動かない
                self.settle();
                self.plan.clear();
                if !remembers {
                    self.forget_loaded();
                    self.usage = None;
                }
                self.loading_from = None;
            }
            // 会話を並べるのに要らないので、編集器が受け取る
            Event::Titled(_) | Event::Commands(_) | Event::Past { .. } => {}
            Event::Ready => {
                self.sign_in.clear();
                self.state = State::Idle;
            }
            Event::SignIn { methods, reason } => {
                // 済んだら、同じ頼みをやり直すので、初めから届く
                self.forget_loaded();
                (self.sign_in, self.sign_in_reason) = (methods, reason);
                self.state = State::SigningIn;
            }
            Event::Said { who, message, text } => self.said(who, message, text),
            Event::Tool(change) => _ = self.tool(change),
            Event::Plan(plan) => self.plan = plan,
            Event::Asked(question) => {
                self.keep_what_is_asked(&question.tool.id);
                let tool = self.tool(question.tool.clone());
                // 頼みと入れ違いに来た問いは、つなぎ役が、やめたと答える
                if self.state != State::Stopping
                    && let Entry::Tool(tool) = Item::change(&mut self.entries[tool])
                {
                    tool.questions.push(question);
                    self.waiting += 1;
                }
            }
            Event::Withdrawn(question) => {
                self.withdraw(Some(question));
            }
            Event::Knobs(knobs) => self.knobs = knobs,
            Event::Usage { used, size } => self.usage = Some((used, size)),
            Event::Rested(how) => {
                self.settle();
                self.list_edited();
                self.state = State::Idle;
                match how {
                    Rest::Finished => {}
                    Rest::Stopped => self.note("Stopped"),
                    Rest::CutShort(reason) => self.note(reason),
                }
            }
            Event::Failed(reason) => self.note(reason),
        }
    }

    fn said(&mut self, who: Speaker, message: Option<String>, text: String) {
        let is_same = |entry: &Entry| matches!(entry, Entry::Said { who: w, message: m, .. } if *w == who && *m == message);
        if let Some(last) = self.entries.last_mut().filter(|last| is_same(&last.entry))
            && let Entry::Said { text: before, .. } = Item::change(last)
        {
            return before.push_str(&text);
        }
        self.entries.push(Item::new(Entry::Said { who, message, text }));
    }

    /// 答えを待っている道具について、また尋ねられる。前の問いの中身を書き替えると、見ていないものを許すことになるので、続きは別の項目に書く。
    fn keep_what_is_asked(&mut self, id: &str) {
        let is_same = |entry: &&Entry| matches!(entry, Entry::Tool(tool) if tool.id == id);
        if let Some(Entry::Tool(tool)) =
            self.entries.iter().skip(self.partner_from).rev().map(|item| &item.entry).find(is_same)
            && !tool.questions.is_empty()
        {
            let next = Tool { questions: Vec::new(), ..tool.clone() };
            self.entries.push(Item::new(Entry::Tool(next)));
        }
    }

    /// 無ければ加える。会話の中の番号を返す。
    fn tool(&mut self, change: ToolChange) -> usize {
        let is_same = |item: &Arc<Item>| matches!(&item.entry, Entry::Tool(tool) if tool.id == change.id);
        // 前の相手が付けた番号とは、重なることがある
        let from = self.partner_from.min(self.entries.len());
        let at = self.entries[from..].iter().rposition(is_same).map(|at| from + at).unwrap_or_else(|| {
            let tool = Tool { id: change.id.clone(), ..Tool::default() };
            self.entries.push(Item::new(Entry::Tool(tool)));
            self.entries.len() - 1
        });
        if let Entry::Tool(tool) = Item::change(&mut self.entries[at]) {
            tool.take(change);
        }
        at
    }
}
