//! 前置引数 (`C-u`、`C-u 12`)。

use crate::command::Prefix;

/// 組み立て中の前置引数。
#[derive(Clone, Debug)]
pub(crate) struct Argument {
    base: Prefix,
    digits: String,
    /// 数を打ち終えた (`C-u 4 C-u`)。次の数字は文字として扱う。
    closed: bool,
}

impl Argument {
    /// `C-u` を押した。押すたびに 4 倍、数を打った後なら数を確定する。
    pub fn universal(previous: Option<Prefix>) -> Self {
        let (base, closed) = match previous {
            None => (Prefix::Universal(4), false),
            Some(Prefix::Universal(n)) => (Prefix::Universal(n.saturating_mul(4)), false),
            Some(number) => (number, true),
        };
        Self { base, digits: String::new(), closed }
    }

    /// 数字なら受け取る。
    pub fn push(&mut self, c: char) -> bool {
        let accepted = !self.closed && (c.is_ascii_digit() || c == '-' && self.digits.is_empty());
        if accepted {
            self.digits.push(c);
        }
        accepted
    }

    pub fn prefix(&self) -> Prefix {
        match self.digits.as_str() {
            "" => self.base,
            "-" => Prefix::Number(-1),
            // 大きすぎれば、向きだけは守る。`-i64::MIN` は溢れるので使わない
            digits => {
                let limit = if digits.starts_with('-') { -i64::MAX } else { i64::MAX };
                Prefix::Number(digits.parse().ok().filter(|n| *n > i64::MIN).unwrap_or(limit))
            }
        }
    }

    pub fn label(&self) -> String {
        match (self.digits.as_str(), self.base) {
            ("", Prefix::Universal(n) | Prefix::Number(n)) => format!("C-u {n}"),
            (digits, _) => format!("C-u {digits}"),
        }
    }
}
