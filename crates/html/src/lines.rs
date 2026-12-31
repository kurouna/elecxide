//! 今読んでいる所の行。

use memchr::memchr_iter;

/// 読む所と一緒に進める。行を尋ねる所が、それぞれに位置を覚えなくてよい。
pub struct Lines<'a> {
    source: &'a str,
    at: usize,
    line: usize,
}

impl<'a> Lines<'a> {
    pub fn new(source: &'a str, line: usize) -> Self {
        Self { source, at: 0, line }
    }

    /// 後ろへだけ進む。
    pub fn go_to(&mut self, at: usize) {
        self.line += memchr_iter(b'\n', &self.source.as_bytes()[self.at..at]).count();
        self.at = at;
    }

    /// `is_part` の続く間を越える。
    pub fn skip(&mut self, is_part: impl Fn(char) -> bool) {
        let rest = &self.source[self.at..];
        self.go_to(self.at + rest.find(|c| !is_part(c)).unwrap_or(rest.len()));
    }

    pub fn now(&self) -> usize {
        self.line
    }
}
