//! 式を計算する。書き方は、掛け算や割り算の優先順位、括弧、関数、C の整数の演算。

mod extract;
mod lexer;
mod names;
mod parser;

use constants::calc::EXPRESSION_MAX_CHARS;

pub use extract::{Extracted, extract_at};

/// `input` の値。`answer` は、式の中の `ans` の値。
pub fn evaluate(input: &str, answer: Option<f64>) -> Result<f64, String> {
    if input.chars().nth(EXPRESSION_MAX_CHARS).is_some() {
        return Err("Expression is too long".into());
    }
    let tokens = lexer::tokens(input)?;
    if tokens.is_empty() {
        return Err("Empty expression".into());
    }
    parser::parse(&tokens, answer)
}

/// 計算の 1 段ごとに通す。溢れた値や数でない値は、次の段でもっともらしい数に化けることがある。
fn fine(value: f64) -> Result<f64, String> {
    if value.is_finite() { Ok(value) } else { Err("Result is not a finite number".into()) }
}
