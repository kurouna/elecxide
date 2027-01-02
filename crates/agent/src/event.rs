//! 編集器とつなぎ役の間の言葉。

use std::path::PathBuf;

use crate::Change;

/// 会話の始め方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opening {
    /// `knobs` は、依頼を受ける前に戻す設定。何も送らないうちに落ちても、選んであったモードを失わない。
    New { knobs: Vec<Knob> },
    /// 前の会話の続き。
    Again {
        id: String,
        /// 前に話したことも届けてもらう。
        replays: bool,
        /// 依頼を受ける前に戻す設定。戻す先が無ければ空。
        knobs: Vec<Knob>,
    },
}

impl Default for Opening {
    fn default() -> Self {
        Self::New { knobs: Vec::new() }
    }
}

impl Opening {
    pub fn knobs(&self) -> &[Knob] {
        let (Self::New { knobs } | Self::Again { knobs, .. }) = self;
        knobs
    }
}

/// 過去の会話。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    pub id: String,
    pub dir: PathBuf,
    /// 相手の付けた題。無ければ空。
    pub title: String,
    /// 最後に話した時刻。ISO 8601。
    pub updated: Option<String>,
}

/// 相手が終わった後で、同じ会話をもう 1 度開けるか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Later {
    #[default]
    Never,
    /// 番号を覚えていれば開ける。
    ById,
    /// 過去の会話の一覧からも選べる。
    Listed,
}

/// エージェントの側で起きたこと。
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// 会話を開き終わった。設定も戻し終えている。続けて、`Ready` が届く。
    Opened {
        id: String,
        /// 前の話の続き。新しく始めたなら偽。
        remembers: bool,
        /// 頼まれたとおりには開けなかったので、待たせた依頼を送ってはいけない、そのわけ。
        holds: Option<String>,
        later: Later,
    },
    /// 会話の題。無くなったら空。
    Titled(String),
    /// 依頼の初めに `/名前` と書いて使えるもののすべて。前のものと入れ替わる。
    Commands(Vec<Choice>),
    /// 見つかった過去の会話。何度かに分けて届く。`is_cut` なら、まだあるが、ここでやめた。
    Past { found: Vec<Past>, is_cut: bool },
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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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
