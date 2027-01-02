//! 編集器とつなぎ役の間の言葉。

use std::path::PathBuf;

use crate::Change;

/// エージェントの側で起きたこと。
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// 依頼を受けられるようになった。
    Ready,
    /// 使う前に、どれかの方法でサインインが要る。
    SignIn {
        methods: Vec<Choice>,
        /// 相手の言ったわけ。無ければ空。
        reason: String,
    },
    /// 話の続き。`message` が同じものは、1 つの話。
    Said { who: Speaker, message: Option<String>, text: String },
    /// 道具の使用。同じ `id` のものは、前のものを書き換える。
    Tool(ToolChange),
    /// やることの一覧。前のものと入れ替わる。
    Plan(Vec<Step>),
    /// 使う人が決めるまで、エージェントは待っている。
    Asked(Question),
    /// エージェントが、その番号の問いを取り下げた。
    Withdrawn(u64),
    /// 変えられる設定のすべて。前のものと入れ替わる。
    Knobs(Vec<Knob>),
    /// 会話に使った量と、使える量 (トークン)。
    Usage { used: u64, size: u64 },
    /// 1 つの依頼についての仕事が終わった。
    Rested(Rest),
    /// 頼んだことができなかった。会話は続けられる。
    Failed(String),
}

/// エージェントに頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Say(String),
    /// 今の依頼をやめる。返事を待っている問いも、答えずにやめたことになる。
    Stop,
    /// `answer` は、選んだ答えの `id`。
    Answer {
        question: u64,
        answer: String,
    },
    /// 設定を変える。
    Turn {
        knob: String,
        value: String,
    },
    SignIn(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    User,
    Agent,
    /// 答える前に考えていること。
    Thought,
}

/// 名前の付いた、選べるもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub about: String,
}

/// 選ぶ設定が、何についてのものか。並べ方を決めるためだけに使う。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    Model,
    /// どこまで尋ねずに働くか。
    Mode,
    #[default]
    Other,
}

/// モデルや許可のしかたなどの、選ぶ設定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Knob {
    pub id: String,
    pub name: String,
    pub role: Role,
    /// 今の値の `id`。
    pub value: String,
    pub choices: Vec<Choice>,
}

impl Knob {
    /// 今の値の名前。
    pub fn shown(&self) -> &str {
        self.choices.iter().find(|c| c.id == self.value).map_or(&self.value, |c| &c.name)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolKind {
    Read,
    Edit,
    Delete,
    Move,
    Search,
    Run,
    Think,
    Fetch,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolState {
    #[default]
    Waiting,
    Running,
    Done,
    Failed,
}

/// 道具の使用の、変わった所。`None` は、前のまま。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolChange {
    pub id: String,
    pub title: Option<String>,
    pub kind: Option<ToolKind>,
    pub state: Option<ToolState>,
    /// 動かすコマンドの全文。
    pub command: Option<String>,
    /// 道具に渡すもののうち、`command` のほか。許可を求めるときに見せる。
    pub input: Option<String>,
    pub places: Option<Vec<Place>>,
    pub content: Option<Vec<ToolContent>>,
}

/// 触っているファイル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    /// 0 から始まる行。
    pub line: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolContent {
    /// Markdown。
    Text(String),
    Change(Change),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub text: String,
    pub state: StepState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Waiting,
    Running,
    Done,
}

/// 道具を使ってよいかの問い。
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// つなぎ役が付けた番号。
    pub id: u64,
    pub tool: ToolChange,
    pub answers: Vec<Answer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub id: String,
    pub name: String,
    pub kind: AnswerKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerKind {
    AllowOnce,
    /// これからも尋ねずに許す。
    AllowAlways,
    RejectOnce,
    RejectAlways,
    /// 意味の分からないもの。
    Other,
}

/// 仕事の終わり方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rest {
    Finished,
    /// 使う人がやめた。
    Stopped,
    /// 終わりまで行けなかった理由。
    CutShort(String),
}
