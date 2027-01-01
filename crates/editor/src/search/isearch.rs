//! 増分検索の状態。本文は変えず、一致した範囲を決めるだけ。

use std::ops::Range;

use constants::migemo::MAX_TEXT;
use migemo::{Query, is_japanese};
use text::{Direction, Pattern, Text};

use crate::event::Request;
use crate::model::buffer::Buffer;
use crate::model::marks::{Marker, Span};

/// 最後にしたこと。後から候補が届いたとき、動いてよいかを決める。
#[derive(Debug)]
enum Step {
    /// 文字を打った。探し直しても、使う人の動いた分は戻らない。
    Typed,
    /// 次の一致へ動いた。
    Moved,
    /// 次の一致が無かった。ここから探した。
    Stuck(Marker),
}

#[derive(Debug)]
pub(crate) struct Search {
    pub query: String,
    pub direction: Direction,
    pub regexp: bool,
    /// 始めたときのカーソル。取りやめたらここへ戻る。
    pub origin: Marker,
    at: Option<Span>,
    /// 最後に見つけた一致。見つからなくなっても残る。
    last: Option<Span>,
    pub pattern: Option<Pattern>,
    pub error: Option<String>,
    pub wrapped: bool,
    case_sensitive: bool,
    /// ローマ字とひらがなで、漢字かな交じりの文も探す。
    pub is_migemo: bool,
    /// 使う人が動いて着いた一致の始まり。言葉がいくつもある検索は、ここから探し直す。前の一致から探すと、`ki` で止まった
    /// 「き」が、`kisha` の「記者」より先にあるとき、飛び越してしまう。
    base: Option<Marker>,
    /// `base` へは、端を回って着いた。
    has_wrapped: bool,
    step: Step,
    /// 候補を待って、まだ探していない。待つ時間の番号。
    pub waiting: Option<Request>,
}

/// かなか漢字のある、長すぎない本文か。
pub(crate) fn is_for_migemo(text: &Text) -> bool {
    text.len() <= MAX_TEXT && text.chunks(0..text.len()).any(|chunk| chunk.contains(is_japanese))
}

impl Search {
    pub fn new(origin: Marker, direction: Direction, regexp: bool, case_sensitive: bool) -> Self {
        Self {
            query: String::new(),
            direction,
            regexp,
            origin,
            at: None,
            last: None,
            pattern: None,
            error: None,
            wrapped: false,
            case_sensitive,
            is_migemo: false,
            base: None,
            has_wrapped: false,
            step: Step::Typed,
            waiting: None,
        }
    }

    /// 日本語も探す問いなら、その読み。
    pub fn read(&self, query: &str) -> Option<Query> {
        self.is_migemo.then(|| Query::read(query)).flatten()
    }

    /// 今の一致。
    pub fn at(&self) -> Option<Range<usize>> {
        self.at.as_ref().map(Span::range)
    }

    pub fn is_failing(&self) -> bool {
        self.at.is_none() && !self.query.is_empty() && self.waiting.is_none()
    }

    /// 検索する文字が変わった。今の一致の始まりから探し直すので、続けて打つ間は同じ所にとどまれる。
    pub fn set_query(&mut self, buffer: &mut Buffer, query: String) {
        let shrunk = !query.starts_with(&self.query) || self.at.is_none();
        // 正規表現は、`ab` に `|cd` を足すと、手前にも合うことがある
        let from = self
            .at()
            .filter(|_| !shrunk && !self.regexp)
            .map_or(self.base.as_ref().unwrap_or(&self.origin).at(), |m| m.start);
        self.query = query;
        if shrunk {
            self.wrapped = self.has_wrapped;
        }
        self.step = Step::Typed;
        self.at = None;
        if self.query.is_empty() {
            (self.base, self.has_wrapped, self.wrapped) = (None, false, false);
        }
        (self.pattern, self.error) = match self.regexp {
            _ if self.query.is_empty() => (None, None),
            true => match Pattern::regexp(&self.query, self.case_sensitive) {
                Ok(p) => (Some(p), None),
                Err(e) => (None, Some(e.to_string())),
            },
            false => (Some(Pattern::literal(&self.query, self.case_sensitive)), None),
        };
        self.look_from(buffer, from);
    }

    /// 検索する文字が変わり、`words` のどれかを探すことになった。
    pub fn set_words(&mut self, buffer: &mut Buffer, query: String, words: &[String]) {
        self.query = query;
        if matches!(self.step, Step::Stuck(_)) {
            self.wrapped = self.has_wrapped;
        }
        self.step = Step::Typed;
        self.error = None;
        self.learn(buffer, words);
    }

    /// 今の文字で探す言葉が増えた。使う人が動いた後なら、動かさない。
    pub fn learn(&mut self, buffer: &mut Buffer, words: &[String]) {
        self.pattern = Some(Pattern::any_of(words, self.case_sensitive));
        match &self.step {
            Step::Moved => {}
            Step::Stuck(from) => {
                let from = from.at();
                self.go_from(buffer, Some(from));
            }
            Step::Typed => {
                let base = self.base.as_ref().unwrap_or(&self.origin).at();
                // 後ろ向きでは、今の一致を伸ばせるなら、そこにとどまる
                let here = self.at().filter(|_| self.direction == Direction::Backward);
                let kept = here.and_then(|here| self.starting_at(buffer.text(), here.start));
                match kept {
                    Some(kept) => self.found(buffer, Some(kept)),
                    None => self.look_from(buffer, base),
                }
            }
        }
    }

    fn starting_at(&self, text: &Text, at: usize) -> Option<Range<usize>> {
        self.pattern.as_ref()?.find_forward(text, at).filter(|m| m.start == at && !m.is_empty())
    }

    fn look_from(&mut self, buffer: &mut Buffer, from: usize) {
        let text = buffer.text();
        let Some(pattern) = &self.pattern else { return };
        let found = match self.direction {
            Direction::Forward => pattern.find_forward(text, from),
            // カーソルの位置から始まる一致も、後方検索の最初の答えになる
            Direction::Backward => self.starting_at(text, from).or_else(|| pattern.find_backward(text, from)),
        };
        self.found(buffer, found);
    }

    /// 次の一致へ。見つからなかった後にもう一度押すと、反対の端から探す。
    pub fn next(&mut self, buffer: &mut Buffer, direction: Direction) {
        let text = buffer.text();
        let turned = direction != self.direction;
        self.direction = direction;
        if self.pattern.is_none() {
            return;
        }
        let from = match (self.at(), direction) {
            (Some(m), Direction::Forward) if m.is_empty() => text.next_grapheme(m.end),
            (Some(m), Direction::Forward) => Some(m.end),
            (Some(m), Direction::Backward) if m.is_empty() => text.prev_grapheme(m.start),
            (Some(m), Direction::Backward) => Some(m.start),
            // 行き止まりで引き返すなら、最後の一致へ戻る
            (None, _) if turned => {
                let last = self.last.as_ref().map_or(self.origin.at()..self.origin.at(), Span::range);
                Some(if direction == Direction::Forward { last.start } else { last.end })
            }
            (None, _) => {
                self.wrapped = true;
                Some(if direction == Direction::Forward { 0 } else { text.len() })
            }
        };
        self.go_from(buffer, from);
    }

    /// 次の一致へ動く。`from` が無ければ、もう先が無い。
    fn go_from(&mut self, buffer: &mut Buffer, from: Option<usize>) {
        let Some(pattern) = &self.pattern else { return };
        let text = buffer.text();
        let found = from.and_then(|from| match self.direction {
            Direction::Forward => pattern.find_forward(text, from),
            Direction::Backward => pattern.find_backward(text, from),
        });
        self.step = match &found {
            Some(m) => {
                (self.base, self.has_wrapped) = (Some(buffer.marker(m.start)), self.wrapped);
                Step::Moved
            }
            None => {
                let end = if self.direction == Direction::Forward { text.len() } else { 0 };
                Step::Stuck(buffer.marker(from.unwrap_or(end)))
            }
        };
        self.found(buffer, found);
    }

    fn found(&mut self, buffer: &mut Buffer, found: Option<Range<usize>>) {
        self.last = found.clone().map(|m| buffer.span(m)).or(self.last.take());
        self.at = found.map(|m| buffer.span(m));
    }

    pub fn cursor(&self) -> Option<usize> {
        self.at().map(|m| if self.direction == Direction::Forward { m.end } else { m.start })
    }

    pub fn label(&self) -> String {
        let mut words = Vec::new();
        if self.is_failing() {
            words.push("failing");
        }
        if self.wrapped {
            words.push("wrapped");
        }
        if self.regexp {
            words.push("regexp");
        }
        if self.is_migemo {
            words.push("migemo");
        }
        words.push("I-search");
        if self.direction == Direction::Backward {
            words.push("backward");
        }
        let mut label = words.join(" ");
        label[..1].make_ascii_uppercase();
        label + ": "
    }
}
