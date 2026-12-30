//! 流れてくる文字を、本文の終わりへの編集に直す。
//!
//! 画面を持たないので、色や位置の指示は捨てる。行の頭に戻って書き直す進み具合の表示だけは、同じ行に重ねる。

use constants::shell::LINE_MAX_BYTES;

/// 本文の終わりへの編集。終わりから `back` バイトを消し、`text` を足す。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub back: usize,
    pub text: String,
}

/// 指示の列の、どこまで来たか。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Escape {
    #[default]
    None,
    /// `ESC` の次を待っている。
    Started,
    /// `ESC (` のような、もう 1 文字で終わるもの。
    One,
    /// `ESC [` の後。引数の文字を持つ。
    Control(String),
    /// `ESC ]` の後の、題名のような文字。
    Title,
}

const ESC: char = '\u{1b}';
const BELL: char = '\u{7}';
const BACKSPACE: char = '\u{8}';
/// 指示の引数は短い。これより長ければ、覚えない。
const ARGUMENT_MAX: usize = 32;

/// まだ終わっていない行と、次に書く所。
#[derive(Clone, Debug, Default)]
pub struct Incoming {
    line: String,
    /// 次に書く位置。必ず文字の境目。
    at: usize,
    escape: Escape,
}

/// 1 回に届いた分から作っている編集。
struct Edit {
    /// 前からある行の長さと、そのうち変えていない頭の部分。
    before: usize,
    kept: usize,
    /// 終わった行。前からある行の、変えていない頭は含まない。
    done: String,
    /// 前からある行を、もう終えた。
    is_past: bool,
}

impl Incoming {
    /// 今の行を、使う人の打った文字が終えた。次は、新しい行の頭から始まる。
    pub fn start_line(&mut self) {
        (self.line, self.at) = (String::new(), 0);
    }

    pub fn take(&mut self, chunk: &str) -> Added {
        self.settle_long_line();
        let mut edit =
            Edit { before: self.line.len(), kept: self.line.len(), done: String::new(), is_past: false };
        let mut rest = chunk;
        while let Some(c) = rest.chars().next() {
            // ほとんどは、ただ続く文字
            let plain = if self.escape == Escape::None && self.at == self.line.len() {
                rest.find(is_order).unwrap_or(rest.len())
            } else {
                0
            };
            if plain > 0 {
                self.line.push_str(&rest[..plain]);
                self.at = self.line.len();
                rest = &rest[plain..];
            } else {
                self.one(c, &mut edit);
                rest = &rest[c.len_utf8()..];
            }
        }
        let start = if edit.is_past { 0 } else { edit.kept };
        edit.done.push_str(&self.line[start..]);
        Added { back: edit.before - edit.kept, text: edit.done }
    }

    /// 改行の来ない行を、際限なく覚えない。
    fn settle_long_line(&mut self) {
        let excess = self.line.len().saturating_sub(LINE_MAX_BYTES);
        if excess > 0 {
            let settled = self.line.ceil_char_boundary(excess);
            self.line.drain(..settled);
            self.at = self.at.saturating_sub(settled);
        }
    }

    fn one(&mut self, c: char, edit: &mut Edit) {
        let escape = std::mem::take(&mut self.escape);
        // 途中でまた始まれば、初めから読み直す。行の終わりは、どの指示も飲み込まない
        match (c, &escape) {
            (ESC, _) => return self.escape = Escape::Started,
            ('\n', _) => return self.write(c, edit),
            _ => {}
        }
        match escape {
            Escape::None => self.write(c, edit),
            Escape::Started => {
                self.escape = match c {
                    '[' => Escape::Control(String::new()),
                    ']' | 'P' | '_' | '^' | 'X' => Escape::Title,
                    '(' | ')' | '*' | '+' | '#' | '%' | ' ' => Escape::One,
                    _ => Escape::None,
                }
            }
            Escape::One => {}
            Escape::Control(argument) => match c {
                '@'..='~' => self.order(c, &argument, edit),
                _ => {
                    let has_room = argument.len() < ARGUMENT_MAX;
                    self.escape = Escape::Control(if has_room {
                        argument + c.encode_utf8(&mut [0; 4])
                    } else {
                        argument
                    });
                }
            },
            Escape::Title => match c {
                // `ESC \` でも終わる
                BELL => {}
                _ => self.escape = Escape::Title,
            },
        }
    }

    /// 行の中の位置と、行の消し方だけに従う。
    fn order(&mut self, name: char, argument: &str, edit: &mut Edit) {
        // `?` などが付いたものは、同じ名前の別の指示
        if argument.starts_with(|c| matches!(c, '<'..='?')) {
            return;
        }
        let first = argument.split(';').next().unwrap_or_default();
        let count = match first.parse::<usize>() {
            Ok(n) => Some(n),
            Err(_) if first.is_empty() => None,
            // 数え切れない大きさ
            Err(_) if first.bytes().all(|b| b.is_ascii_digit()) => Some(usize::MAX),
            Err(_) => return,
        };
        match (name, count) {
            ('G', n) => self.at = self.nth(n.unwrap_or(1).max(1) - 1),
            ('C', n) => self.at = self.nth(self.column().saturating_add(n.unwrap_or(1).max(1))),
            ('D', n) => self.at = self.nth(self.column().saturating_sub(n.unwrap_or(1).max(1))),
            ('K' | 'J', None | Some(0)) => self.cut(self.at, edit),
            ('K', Some(2)) => {
                self.cut(0, edit);
                self.at = 0;
            }
            _ => {}
        }
    }

    fn column(&self) -> usize {
        self.line[..self.at].chars().count()
    }

    fn nth(&self, n: usize) -> usize {
        self.line.char_indices().nth(n).map_or(self.line.len(), |(at, _)| at)
    }

    fn cut(&mut self, at: usize, edit: &mut Edit) {
        self.line.truncate(at);
        edit.touch(at);
    }

    fn write(&mut self, c: char, edit: &mut Edit) {
        match c {
            '\r' => self.at = 0,
            '\n' => {
                let start = if edit.is_past { 0 } else { edit.kept };
                edit.done.push_str(&self.line[start..]);
                edit.done.push('\n');
                edit.is_past = true;
                self.line.clear();
                self.at = 0;
            }
            BACKSPACE => self.at = self.line[..self.at].char_indices().next_back().map_or(0, |(at, _)| at),
            c if is_order(c) => {}
            c => {
                let old = self.line[self.at..].chars().next();
                if old != Some(c) {
                    edit.touch(self.at);
                    self.line.replace_range(
                        self.at..self.at + old.map_or(0, char::len_utf8),
                        c.encode_utf8(&mut [0; 4]),
                    );
                }
                self.at += c.len_utf8();
            }
        }
    }
}

impl Edit {
    /// 今の行の `at` から後ろを変えた。
    fn touch(&mut self, at: usize) {
        if !self.is_past {
            self.kept = self.kept.min(at);
        }
    }
}

/// そのまま書く文字ではない。
fn is_order(c: char) -> bool {
    c.is_control() && c != '\t'
}
