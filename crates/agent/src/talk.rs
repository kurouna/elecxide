//! 会話の今の様子。届いたことを順に取り込む。

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use crate::{
    Choice, Event, Knob, Place, Question, Rest, Speaker, Step, ToolChange, ToolContent, ToolKind, ToolState,
};

/// 1 つの会話。描くために裏へ渡せるよう、写すのは軽い。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    /// 仕事をするフォルダ。中のファイルは、ここからの名前で見せる。
    pub root: PathBuf,
    entries: Vec<Arc<Entry>>,
    /// 標準と違う見せ方にした所。
    folds: BTreeSet<usize>,
    pub plan: Vec<Step>,
    pub knobs: Vec<Knob>,
    /// 使った量と、使える量。
    pub usage: Option<(u64, u64)>,
    pub sign_in: Vec<Choice>,
    /// 仕事が終わったら送る依頼。
    pub queue: VecDeque<String>,
    pub state: State,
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
}

/// 道具の使用。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tool {
    pub id: String,
    pub title: String,
    pub kind: ToolKind,
    pub state: ToolState,
    pub command: Option<String>,
    pub places: Vec<Place>,
    pub content: Vec<ToolContent>,
    /// 答えを待っている問い。
    pub questions: Vec<Question>,
}

impl Tool {
    fn take(&mut self, change: ToolChange) {
        fn put<T>(to: &mut T, from: Option<T>) {
            from.into_iter().for_each(|from| *to = from);
        }
        put(&mut self.title, change.title);
        put(&mut self.kind, change.kind);
        put(&mut self.state, change.state);
        put(&mut self.command, change.command.map(Some));
        put(&mut self.places, change.places);
        put(&mut self.content, change.content);
    }
}

impl Talk {
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().map(|entry| &**entry)
    }

    /// 仕事の途中。
    pub fn is_busy(&self) -> bool {
        matches!(self.state, State::Working | State::Stopping)
    }

    /// 答えを待っている、いちばん古い問い。
    pub fn question(&self) -> Option<&Question> {
        self.entries().find_map(|entry| match entry {
            Entry::Tool(tool) => tool.questions.first(),
            _ => None,
        })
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
        self.entries.push(Arc::new(Entry::Note(text.into())));
    }

    /// 依頼を送った。
    pub fn asked(&mut self, text: String) {
        self.entries.push(Arc::new(Entry::Said { who: Speaker::User, message: None, text }));
        // 前の仕事の計画は、もう進まない
        self.plan.clear();
        self.state = State::Working;
    }

    /// 問いに答えた。無い問いなら `false`。
    pub fn answered(&mut self, question: u64, answer: &str) -> bool {
        let has = |tool: &Tool| {
            tool.questions.iter().any(|q| q.id == question && q.answers.iter().any(|a| a.id == answer))
        };
        let Some(tool) = self.tools().find(|tool| has(tool)) else { return false };
        tool.questions.retain(|q| q.id != question);
        true
    }

    /// 話せなくなった。待っていたものは、もう来ない。
    pub fn end(&mut self) {
        self.settle();
        self.sign_in.clear();
        self.state = State::Over;
    }

    /// 書き換えると、裏へ渡した写しから離れる。触るのは、終わっていないものだけにする。
    fn tools(&mut self) -> impl Iterator<Item = &mut Tool> {
        let is_open = |entry: &Arc<Entry>| matches!(&**entry, Entry::Tool(t) if !t.questions.is_empty() || matches!(t.state, ToolState::Waiting | ToolState::Running));
        self.entries.iter_mut().filter(move |entry| is_open(entry)).filter_map(|entry| {
            match Arc::make_mut(entry) {
                Entry::Tool(tool) => Some(tool),
                _ => None,
            }
        })
    }

    /// 終わっていない道具は、もう動かない。
    fn settle(&mut self) {
        for tool in self.tools() {
            tool.questions.clear();
            if tool.state != ToolState::Done {
                tool.state = ToolState::Failed;
            }
        }
    }

    pub fn take(&mut self, event: Event) {
        match event {
            Event::Ready => {
                self.sign_in.clear();
                self.state = State::Idle;
            }
            Event::SignIn(methods) => {
                self.sign_in = methods;
                self.state = State::SigningIn;
            }
            Event::Said { who, message, text } => self.said(who, message, text),
            Event::Tool(change) => _ = self.tool(change),
            Event::Plan(plan) => self.plan = plan,
            Event::Asked(question) => {
                let tool = self.tool(question.tool.clone());
                if let Entry::Tool(tool) = Arc::make_mut(&mut self.entries[tool]) {
                    tool.questions.push(question);
                }
            }
            Event::Withdrawn(question) => {
                self.tools().for_each(|tool| tool.questions.retain(|q| q.id != question));
            }
            Event::Knobs(knobs) => self.knobs = knobs,
            Event::Usage { used, size } => self.usage = Some((used, size)),
            Event::Rested(how) => {
                self.settle();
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
        if let Some(last) = self.entries.last_mut().filter(|last| is_same(last))
            && let Entry::Said { text: before, .. } = Arc::make_mut(last)
        {
            return before.push_str(&text);
        }
        self.entries.push(Arc::new(Entry::Said { who, message, text }));
    }

    /// 無ければ加える。会話の中の番号を返す。
    fn tool(&mut self, change: ToolChange) -> usize {
        let is_same = |entry: &Arc<Entry>| matches!(&**entry, Entry::Tool(tool) if tool.id == change.id);
        let at = self.entries.iter().rposition(is_same).unwrap_or_else(|| {
            let tool = Tool { id: change.id.clone(), ..Tool::default() };
            self.entries.push(Arc::new(Entry::Tool(tool)));
            self.entries.len() - 1
        });
        if let Entry::Tool(tool) = Arc::make_mut(&mut self.entries[at]) {
            tool.take(change);
        }
        at
    }
}
