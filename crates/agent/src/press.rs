//! 会話の中の、押せる所。文書のリンクとして見せるので、文字にして持つ。

use std::path::PathBuf;

use serde_json::{Value, json};

/// 押したら起こること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Answer {
        question: u64,
        answer: String,
    },
    /// 詳しく見せるか、隠す。会話の中の番号。
    Fold(usize),
    Open {
        path: PathBuf,
        line: Option<usize>,
    },
    /// 変えたファイルを、前のものと比べる。どちらも番号。
    Compare {
        entry: usize,
        file: usize,
    },
    /// 変えたファイルの保管庫の、すべての変更。会話の中の番号。
    Changes(usize),
    SignIn(String),
    /// 手元の端末でサインインしたので、起こし直す。
    StartAgain,
    /// まだ送っていない依頼を取り戻す。
    Unqueue(u64),
    /// エージェントの書いたリンク。
    Link(String),
}

impl Press {
    /// リンクの行き先に書く文字。`parse` で元に戻る。
    ///
    /// エージェントの書いた行き先も、必ず `Link` として包む。だから、許可のボタンに見せかけた行き先を文に書かれても、
    /// 許可したことにはならない。
    pub fn to_link(&self) -> String {
        match self {
            Self::Answer { question, answer } => json!(["answer", question, answer]),
            Self::Fold(entry) => json!(["fold", entry]),
            Self::Open { path, line } => json!(["open", path.to_string_lossy(), line]),
            Self::Compare { entry, file } => json!(["compare", entry, file]),
            Self::Changes(entry) => json!(["changes", entry]),
            Self::SignIn(method) => json!(["sign-in", method]),
            Self::StartAgain => json!(["start-again"]),
            Self::Unqueue(id) => json!(["unqueue", id]),
            Self::Link(to) => json!(["link", to]),
        }
        .to_string()
    }

    pub fn parse(link: &str) -> Option<Self> {
        let parts: Vec<Value> = serde_json::from_str(link).ok()?;
        let text = |n: usize| parts.get(n)?.as_str().map(str::to_owned);
        let number = |n: usize| usize::try_from(parts.get(n)?.as_u64()?).ok();
        Some(match text(0)?.as_str() {
            "answer" => Self::Answer { question: parts.get(1)?.as_u64()?, answer: text(2)? },
            "fold" => Self::Fold(number(1)?),
            "open" => Self::Open { path: text(1)?.into(), line: number(2) },
            "compare" => Self::Compare { entry: number(1)?, file: number(2)? },
            "changes" => Self::Changes(number(1)?),
            "sign-in" => Self::SignIn(text(1)?),
            "start-again" => Self::StartAgain,
            "unqueue" => Self::Unqueue(parts.get(1)?.as_u64()?),
            "link" => Self::Link(text(1)?),
            _ => return None,
        })
    }
}
