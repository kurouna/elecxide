//! 増分検索の状態。本文は変えず、一致した範囲を決めるだけ。

use std::ops::Range;

use text::{Direction, Pattern};

use crate::model::buffer::Buffer;
use crate::model::marker::{Marker, Span};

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
        }
    }

    /// 今の一致。
    pub fn at(&self) -> Option<Range<usize>> {
        self.at.as_ref().map(Span::range)
    }

    pub fn is_failing(&self) -> bool {
        self.at.is_none() && !self.query.is_empty()
    }

    /// 検索する文字が変わった。今の一致の始まりから探し直すので、続けて打つ間は同じ所にとどまれる。
    pub fn set_query(&mut self, buffer: &mut Buffer, query: String) {
        let text = buffer.text();
        let shrunk = !query.starts_with(&self.query) || self.at.is_none();
        let from = self.at().filter(|_| !shrunk).map_or(self.origin.at(), |m| m.start);
        self.query = query;
        self.wrapped &= !shrunk;
        self.at = None;
        (self.pattern, self.error) = match self.regexp {
            _ if self.query.is_empty() => (None, None),
            true => match Pattern::regexp(&self.query, self.case_sensitive) {
                Ok(p) => (Some(p), None),
                Err(e) => (None, Some(e.to_string())),
            },
            false => (Some(Pattern::literal(&self.query, self.case_sensitive)), None),
        };
        let Some(pattern) = &self.pattern else { return };
        let found = match self.direction {
            Direction::Forward => pattern.find_forward(text, from),
            // カーソルの位置から始まる一致も、後方検索の最初の答えになる
            Direction::Backward => pattern
                .find_forward(text, from)
                .filter(|m| m.start == from && !m.is_empty())
                .or_else(|| pattern.find_backward(text, from)),
        };
        self.found(buffer, found);
    }

    /// 次の一致へ。見つからなかった後にもう一度押すと、反対の端から探す。
    pub fn next(&mut self, buffer: &mut Buffer, direction: Direction) {
        let text = buffer.text();
        let turned = direction != self.direction;
        self.direction = direction;
        let Some(pattern) = &self.pattern else { return };
        let found = match (self.at(), direction) {
            (Some(m), Direction::Forward) => {
                let from = if m.is_empty() { text.next_grapheme(m.end) } else { Some(m.end) };
                from.and_then(|from| pattern.find_forward(text, from))
            }
            (Some(m), Direction::Backward) if m.is_empty() => {
                text.prev_grapheme(m.start).and_then(|before| pattern.find_backward(text, before))
            }
            (Some(m), Direction::Backward) => pattern.find_backward(text, m.start),
            // 行き止まりで引き返すなら、最後の一致へ戻る
            (None, _) if turned => {
                let last = self.last.as_ref().map_or(self.origin.at()..self.origin.at(), Span::range);
                match direction {
                    Direction::Forward => pattern.find_forward(text, last.start),
                    Direction::Backward => pattern.find_backward(text, last.end),
                }
            }
            (None, _) => {
                self.wrapped = true;
                match direction {
                    Direction::Forward => pattern.find_forward(text, 0),
                    Direction::Backward => pattern.find_backward(text, text.len()),
                }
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
        words.push("I-search");
        if self.direction == Direction::Backward {
            words.push("backward");
        }
        let mut label = words.join(" ");
        label[..1].make_ascii_uppercase();
        label + ": "
    }
}
