//! 式を語に分ける。

use std::fmt;

use crate::literal::literal;
use crate::reader::{Reader, is_word, is_word_start};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Token {
    /// 値と、書かれていたとおりの文字。
    Number(f64, String),
    /// 小文字にそろえた名前。
    Name(String),
    Symbol(&'static str),
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(_, text) | Self::Name(text) => f.write_str(text),
            Self::Symbol(symbol) => f.write_str(symbol),
        }
    }
}

const SYMBOLS: &[&str] = &["+", "-", "*", "/", "%", "^", "(", ")", ",", "&", "|", "~", "!", "<<", ">>"];

pub(super) fn tokens(input: &str) -> Result<Vec<Token>, String> {
    let mut r = Reader::new(input);
    let mut tokens = Vec::new();
    // 開いている括弧が、関数の引数のものか。引数の間の `,` を、桁区切りと読まないため
    let mut calls = Vec::new();
    while let Some(c) = r.peek() {
        let start = r.at;
        if c.is_whitespace() {
            r.bump();
        } else if c.is_ascii_digit() || c == '.' {
            let grouping = calls.last() != Some(&true);
            let value = literal(&mut r, grouping, true).map(|l| l.to_f64());
            let value = value.ok_or_else(|| format!("Unexpected character: {c}"))?;
            let text = r.since(start);
            if !value.is_finite() {
                return Err(format!("Number out of range: {text}"));
            }
            tokens.push(Token::Number(value, text));
        } else if is_word_start(c) {
            r.skip(is_word);
            tokens.push(Token::Name(r.since(start).to_ascii_lowercase()));
        } else {
            let symbol = symbol(&mut r).ok_or_else(|| format!("Unexpected character: {c}"))?;
            match symbol {
                "(" => calls.push(matches!(tokens.last(), Some(Token::Name(_)))),
                ")" => _ = calls.pop(),
                _ => {}
            }
            tokens.push(Token::Symbol(symbol));
        }
    }
    Ok(tokens)
}

fn symbol(r: &mut Reader<'_>) -> Option<&'static str> {
    let first = r.bump()?;
    let is_double = matches!(first, '<' | '>') && r.eat(|c| c == first).is_some();
    SYMBOLS.iter().copied().find(|s| s.starts_with(first) && (s.len() == 2) == is_double)
}
