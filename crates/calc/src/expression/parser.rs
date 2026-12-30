//! 語の並びを、優先順位に従って計算する。

use constants::calc::MAX_NESTING;

use super::fine;
use super::lexer::Token;
use super::names::{constant, factorial, function, int32, shift_left, shift_right};

type Outcome = Result<f64, String>;

/// 左から順に計算する演算子。弱いものから。
const LEVELS: &[&[&str]] = &[&["|"], &["&"], &["<<", ">>"], &["+", "-"], &["*", "/", "%"]];

pub(super) fn parse(tokens: &[Token], answer: Option<f64>) -> Outcome {
    let mut parser = Parser { tokens, answer, depth: 0 };
    let value = parser.binary(0)?;
    match parser.tokens.first() {
        Some(rest) => Err(format!("Unexpected token: {rest}")),
        None => Ok(value),
    }
}

struct Parser<'a> {
    /// まだ読んでいない語。
    tokens: &'a [Token],
    answer: Option<f64>,
    depth: usize,
}

impl Parser<'_> {
    fn eat(&mut self, symbols: &[&'static str]) -> Option<&'static str> {
        let Some((Token::Symbol(symbol), rest)) = self.tokens.split_first() else { return None };
        let symbol = symbols.iter().find(|s| *s == symbol)?;
        self.tokens = rest;
        Some(symbol)
    }

    fn expect(&mut self, symbol: &'static str) -> Result<(), String> {
        match self.eat(&[symbol]) {
            Some(_) => Ok(()),
            None => Err(match self.tokens.first() {
                Some(token) => format!("Expected {symbol} before {token}"),
                None => format!("Expected {symbol}"),
            }),
        }
    }

    fn binary(&mut self, level: usize) -> Outcome {
        let Some(symbols) = LEVELS.get(level) else { return self.unary() };
        let mut left = self.binary(level + 1)?;
        while let Some(symbol) = self.eat(symbols) {
            left = operate(symbol, left, self.binary(level + 1)?)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Outcome {
        match self.eat(&["-", "+", "~"]) {
            Some("-") => Ok(-self.unary()?),
            Some("+") => self.unary(),
            Some(not) => Ok(f64::from(!int32(self.unary()?, not)?)),
            None => self.power(),
        }
    }

    /// `-2^2` は -4、`2^-1` は 0.5、`2^3^2` は右から。
    fn power(&mut self) -> Outcome {
        let base = self.postfix()?;
        if self.eat(&["^"]).is_some() { fine(base.powf(self.unary()?)) } else { Ok(base) }
    }

    /// `3!^2` は 36、`2^3!` は 64。
    fn postfix(&mut self) -> Outcome {
        let mut value = self.primary()?;
        while self.eat(&["!"]).is_some() {
            value = factorial(value)?;
        }
        Ok(value)
    }

    fn primary(&mut self) -> Outcome {
        if self.eat(&["("]).is_some() {
            let value = self.nested(|p| p.binary(0))?;
            self.expect(")")?;
            return Ok(value);
        }
        let (token, rest) = self.tokens.split_first().ok_or("Unexpected end of expression")?;
        match token {
            Token::Number(value, _) => {
                self.tokens = rest;
                Ok(*value)
            }
            Token::Name(name) => {
                self.tokens = rest;
                self.named(name)
            }
            Token::Symbol(symbol) => Err(format!("Unexpected token: {symbol}")),
        }
    }

    fn named(&mut self, name: &str) -> Outcome {
        if let Some(function) = function(name) {
            self.expect("(")?;
            return function.call(name, &self.args()?);
        }
        let answer = self.answer.filter(|_| name == "ans");
        answer.or_else(|| constant(name)).ok_or_else(|| format!("Unknown name: {name}"))
    }

    fn args(&mut self) -> Result<Vec<f64>, String> {
        let mut args = Vec::new();
        if self.eat(&[")"]).is_some() {
            return Ok(args);
        }
        self.nested(|p| {
            args.push(p.binary(0)?);
            while p.eat(&[","]).is_some() {
                args.push(p.binary(0)?);
            }
            Ok(())
        })?;
        self.expect(")")?;
        Ok(args)
    }

    fn nested<T>(&mut self, body: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err("Expression is nested too deeply".into());
        }
        let result = body(self);
        self.depth -= 1;
        result
    }
}

fn operate(symbol: &str, a: f64, b: f64) -> Outcome {
    let bits = |f: fn(i32, i32) -> i32| Ok(f64::from(f(int32(a, symbol)?, int32(b, symbol)?)));
    match symbol {
        "/" | "%" if b == 0. => Err("Division by zero".into()),
        "+" => fine(a + b),
        "-" => fine(a - b),
        "*" => fine(a * b),
        "/" => fine(a / b),
        "%" => fine(a % b),
        "|" => bits(|a, b| a | b),
        "&" => bits(|a, b| a & b),
        "<<" => bits(shift_left),
        _ => bits(shift_right),
    }
}
