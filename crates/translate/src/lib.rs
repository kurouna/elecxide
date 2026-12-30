//! 翻訳の、エンジンによらないところ。何をどう頼み、何が起きるかだけを決める。

mod language;
mod pieces;
mod run;

use std::sync::LazyLock;

use constants::translate::MAX_CHARS;
use icu_segmenter::{SentenceSegmenter, SentenceSegmenterBorrowed, options::SentenceBreakInvariantOptions};

pub use language::{LANGUAGES, Language, default_target};
pub use pieces::{Piece, pieces};
pub use run::{Answer, Engine, Halt, Passage, Translation, translate};

static SENTENCES: LazyLock<SentenceSegmenterBorrowed<'static>> =
    LazyLock::new(|| SentenceSegmenter::new(SentenceBreakInvariantOptions::default()));

/// 日本語に訳すときの文体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Polite,
    Plain,
}

/// 訳してほしいもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub text: String,
    pub target: &'static Language,
    /// 決めなければ、モデルに任せる。
    pub style: Option<Style>,
}

/// 頼むこと。番号は頼む側が付け、起きたことに付いて返る。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// 前の翻訳が終わっていなければ、それをやめて始める。
    Translate(u64, Job),
    /// やめる。エンジンは、次のために残る。
    Cancel(u64),
}

/// 起きたこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// エンジンを起こしている。
    Starting,
    /// `total` 個の片のうち、`done` 個を訳し終えた。
    Progress { done: usize, total: usize },
    /// 訳文の続き。片の前後の空白などは、`Finished` の訳文が正しい。
    Text(String),
    /// 終わった。できなければ、その理由。やめたときは、何も言わない。
    Finished(Result<Translation, String>),
}

/// 番号の付いた頼みに、起きたこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub job: u64,
    pub event: Event,
}

/// 訳せる文か。待たせる前に確かめる。
pub fn check<'a>(text: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let (mut chars, mut is_blank) = (0, true);
    for part in text {
        chars += part.chars().count();
        is_blank &= part.trim().is_empty();
    }
    if is_blank {
        return Err("Nothing to translate".into());
    }
    if chars > MAX_CHARS {
        return Err(format!("Text is too long to translate ({chars} characters, limit {MAX_CHARS})"));
    }
    Ok(())
}
