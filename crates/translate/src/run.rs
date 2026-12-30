//! 1 つの頼みを、片ごとにエンジンへ渡して訳す。

use std::collections::VecDeque;

use constants::translate::{HISTORY, PIECE_CHARS};

use crate::pieces::joint;
use crate::{Event, Job, Language, Piece, Style, pieces};

/// 訳す相手。モデルやプロンプトのことは、これを実装する側だけが知る。
pub trait Engine {
    /// 待たせずに訳し始められるか。
    fn is_ready(&mut self) -> bool;

    /// 訳せるようにする。長く掛かってよい。
    fn prepare(&mut self) -> Result<(), Halt>;

    /// 1 つの片を訳す。訳文が届くたびに `hear` に渡し、終わったら全体を返す。
    fn translate(&mut self, passage: &Passage<'_>, hear: &mut dyn FnMut(&str)) -> Result<Answer, Halt>;
}

/// 1 度に訳すもの。
pub struct Passage<'a> {
    pub text: &'a str,
    pub target: &'static Language,
    pub style: Option<Style>,
    /// 前の片の、原文と訳文。古い順。長すぎるなら、使わなくてよい。
    pub history: &'a [(String, String)],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub text: String,
    /// 長さの上限で切れた。
    pub is_cut: bool,
}

/// 訳し終えずにやめた。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Halt {
    /// やめるように言われた。
    Canceled,
    Failed(String),
}

/// 訳し終えたもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translation {
    pub text: String,
    /// 長さの上限で切れた片があった。
    pub is_cut: bool,
    /// 訳が空で返り、原文のまま残した片の数。
    pub untranslated: usize,
}

impl Translation {
    /// 終わったことを伝える 1 行。訳し落としは、黙っていると気づけない。
    pub fn summary(&self, target: &Language) -> String {
        let cut = self.is_cut.then(|| "some blocks were cut off at the output limit".to_owned());
        let left = match self.untranslated {
            0 => None,
            1 => Some("1 block came back empty and was left as is".to_owned()),
            n => Some(format!("{n} blocks came back empty and were left as is")),
        };
        let notes: Vec<_> = cut.into_iter().chain(left).collect();
        let notes = if notes.is_empty() { String::new() } else { format!(" ({})", notes.join("; ")) };
        format!("Translated into {}{notes}", target.name)
    }
}

/// 前後の空白を落としながら流す。終わりの空白は、続きが来るまで持っておく。
#[derive(Default)]
struct Trim {
    has_begun: bool,
    held: String,
}

impl Trim {
    fn take(&mut self, part: &str) -> String {
        let part = if self.has_begun { part } else { part.trim_start() };
        self.has_begun |= !part.is_empty();
        let body = part.trim_end();
        if body.is_empty() {
            self.held += part;
            return String::new();
        }
        let out = std::mem::take(&mut self.held) + body;
        part[body.len()..].clone_into(&mut self.held);
        out
    }
}

/// `job` を訳す。`tell` には、終わったこと以外が届く。
pub fn translate(
    job: &Job,
    engine: &mut dyn Engine,
    tell: &mut dyn FnMut(Event),
) -> Result<Translation, Halt> {
    let all = pieces(&job.text, PIECE_CHARS);
    let total = all.iter().filter(|p| matches!(p, Piece::Translate(_))).count();
    if !engine.is_ready() {
        tell(Event::Starting);
        engine.prepare()?;
    }
    tell(Event::Progress { done: 0, total });
    let (mut out, mut done, mut history) = (Translation::default(), 0, VecDeque::new());
    for piece in all {
        let text = match piece {
            Piece::Keep(gap) => gap,
            Piece::Join(gap) => joint(gap, job.target),
            Piece::Translate(text) => {
                let passage = Passage {
                    text,
                    target: job.target,
                    style: job.style.filter(|_| job.target.has_styles()),
                    history: history.make_contiguous(),
                };
                let mut trim = Trim::default();
                let answer = engine.translate(&passage, &mut |part| {
                    let part = trim.take(part);
                    if !part.is_empty() {
                        tell(Event::Text(part));
                    }
                })?;
                out.is_cut |= answer.is_cut;
                done += 1;
                tell(Event::Progress { done, total });
                let translated = answer.text.trim();
                if !translated.is_empty() {
                    out.text += translated;
                    history.push_back((text.to_owned(), translated.to_owned()));
                    if history.len() > HISTORY {
                        history.pop_front();
                    }
                    continue;
                }
                // 段落を黙って消さず、原文のまま残す
                out.untranslated += 1;
                text
            }
        };
        out.text += text;
        if !text.is_empty() {
            tell(Event::Text(text.to_owned()));
        }
    }
    Ok(out)
}
