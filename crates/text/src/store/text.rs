use std::{borrow::Cow, ops::Range};

use crate::store::piece_tree::Tree;

/// 行と桁。どちらも 0 始まりで、桁は行頭からのバイト数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineCol {
    pub line: usize,
    pub col: usize,
}

impl LineCol {
    /// ここに `s` を置いたときの、その終わり。
    pub(crate) fn after(self, s: &str) -> Self {
        match memchr::memrchr(b'\n', s.as_bytes()) {
            None => Self { line: self.line, col: self.col + s.len() },
            Some(last) => Self {
                line: self.line + memchr::memchr_iter(b'\n', s.as_bytes()).count(),
                col: s.len() - last - 1,
            },
        }
    }
}

/// 本文。`clone()` は O(1) で、写しは元の編集の影響を受けない。
///
/// 範囲外の位置は末尾へ、文字の途中の位置は文字の先頭へ丸める。
#[derive(Clone, Default)]
pub struct Text {
    tree: Tree,
}

impl From<String> for Text {
    fn from(s: String) -> Self {
        Self { tree: Tree::from_string(s) }
    }
}

impl From<&str> for Text {
    fn from(s: &str) -> Self {
        s.to_owned().into()
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.chunks(0..self.len()).try_for_each(|c| f.write_str(c))
    }
}

impl std::fmt::Debug for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Text({} bytes, {} lines)", self.len(), self.line_count())
    }
}

impl Text {
    pub fn len(&self) -> usize {
        self.tree.bytes()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 改行の数 + 1。空の本文も 1 行と数える。
    pub fn line_count(&self) -> usize {
        self.tree.newlines() + 1
    }

    /// 範囲を置き換え、実際に置き換えた範囲を返す。
    pub fn replace(&mut self, range: Range<usize>, s: &str) -> Range<usize> {
        let range = self.clip(range);
        if !range.is_empty() || !s.is_empty() {
            self.tree = self.tree.replaced(range.start, range.end, s);
        }
        range
    }

    /// 本文に収まり、文字を分断しない範囲。始端は文字の先頭へ、終端は文字の末尾へ広げる。
    pub fn clip(&self, range: Range<usize>) -> Range<usize> {
        let start = self.floor(range.start);
        if range.end <= range.start { start..start } else { start..self.ceil(range.end) }
    }

    /// `at` 以前でいちばん近い文字の境界。
    pub fn floor(&self, at: usize) -> usize {
        if at >= self.len() {
            return self.len();
        }
        self.tree.chunk_at(at).map_or(0, |(chunk, start)| start + chunk.floor_char_boundary(at - start))
    }

    /// `at` 以後でいちばん近い文字の境界。
    pub fn ceil(&self, at: usize) -> usize {
        if at >= self.len() {
            return self.len();
        }
        self.tree.chunk_at(at).map_or(0, |(chunk, start)| start + chunk.ceil_char_boundary(at - start))
    }

    /// `at` を含む塊と、その先頭の位置。塊は文字の途中で切れない。空の本文では `None`。
    pub fn chunk_at(&self, at: usize) -> Option<(&str, usize)> {
        self.tree.chunk_at(at)
    }

    /// 範囲の本文を、写さずに塊で返す。
    pub fn chunks(&self, range: Range<usize>) -> impl Iterator<Item = &str> {
        let range = self.clip(range);
        let mut at = range.start;
        std::iter::from_fn(move || {
            if at >= range.end {
                return None;
            }
            let (chunk, start) = self.tree.chunk_at(at)?;
            let part = &chunk[at - start..chunk.len().min(range.end - start)];
            at += part.len();
            Some(part)
        })
    }

    /// 範囲の本文。1 つの塊に収まれば写さない。
    pub fn slice(&self, range: Range<usize>) -> Cow<'_, str> {
        let range = self.clip(range);
        let mut chunks = self.chunks(range.clone());
        match chunks.next() {
            None => Cow::Borrowed(""),
            Some(first) if first.len() == range.len() => Cow::Borrowed(first),
            Some(first) => {
                let mut out = String::with_capacity(range.len());
                out.push_str(first);
                out.extend(chunks);
                Cow::Owned(out)
            }
        }
    }

    pub fn char_at(&self, at: usize) -> Option<char> {
        if at >= self.len() {
            return None;
        }
        let at = self.floor(at);
        let (chunk, start) = self.tree.chunk_at(at)?;
        chunk[at - start..].chars().next()
    }

    pub fn char_before(&self, at: usize) -> Option<char> {
        let at = self.floor(at);
        self.char_at(at.checked_sub(1)?)
    }

    /// 行頭の位置。最後の行より後ろは末尾。
    pub fn line_start(&self, line: usize) -> usize {
        if line == 0 { 0 } else { self.tree.after_newline(line).unwrap_or(self.len()) }
    }

    /// 行の範囲 (改行を含まない)。
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let start = self.line_start(line);
        let end = self.tree.after_newline(line + 1).map_or(self.len(), |next| next - 1);
        start..end.max(start)
    }

    pub fn line(&self, line: usize) -> Cow<'_, str> {
        self.slice(self.line_range(line))
    }

    pub fn line_of(&self, at: usize) -> usize {
        self.tree.newlines_before(at.min(self.len()))
    }

    pub fn line_col(&self, at: usize) -> LineCol {
        let at = self.floor(at);
        let line = self.line_of(at);
        LineCol { line, col: at - self.line_start(line) }
    }

    /// 行と桁から位置へ。行末を越える桁は行末、最後の行を越える行は末尾。
    pub fn offset_of(&self, at: LineCol) -> usize {
        if at.line >= self.line_count() {
            return self.len();
        }
        let range = self.line_range(at.line);
        self.floor(range.start.saturating_add(at.col).min(range.end))
    }

    /// 木の内部の食い違い (テスト用)。正しければ空。
    pub fn structure_errors(&self) -> Vec<String> {
        self.tree.errors()
    }

    /// 木の piece の数 (テストと計測用)。
    pub fn piece_count(&self) -> usize {
        self.tree.piece_count()
    }
}
