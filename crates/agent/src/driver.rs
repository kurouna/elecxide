//! つなぎ役の形。

use crate::{Event, Order};

/// 行をやり取りするエージェントとの、話し方の計算。プロセスにも時計にも触らないので、文字だけで試験できる。
pub trait Driver {
    /// 相手が起きたとき。
    fn begin(&mut self) -> Vec<Act>;

    /// 1 行届いたとき。
    fn hear(&mut self, line: &str) -> Vec<Act>;

    /// 編集器に頼まれたとき。
    fn tell(&mut self, order: Order) -> Vec<Act>;
}

/// つなぎ役がすること。
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// 1 行を送る。改行は含まない。
    Write(String),
    Report(Event),
    /// 話を続けられない理由。
    GiveUp(String),
    /// 用が済んだ。誤りではない。
    Done,
}
