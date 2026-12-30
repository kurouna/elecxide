//! 打って送る所の履歴。シェルとエージェントで使う。

use constants::shell::HISTORY_MAX;

#[derive(Debug, Default)]
pub(super) struct Sent {
    /// 古い順。
    all: Vec<String>,
    /// 履歴の中の位置と、たどる前に打っていた文字。
    recalled: Option<(usize, String)>,
}

impl Sent {
    /// 送った。続けて同じものを送っても、1 度だけ残す。
    pub fn push(&mut self, text: &str) {
        self.recalled = None;
        if !text.trim().is_empty() && self.all.last().is_none_or(|last| last != text) {
            self.all.push(text.to_owned());
            if self.all.len() > HISTORY_MAX {
                self.all.remove(0);
            }
        }
    }

    /// 1 つ前か後のもの。`typed` は、今打ってある文字。たどり終えたら、初めの文字に戻る。
    pub fn recall(&mut self, typed: String, direction: isize) -> Result<String, String> {
        let last = self.all.len();
        let (at, draft) = self.recalled.take().unwrap_or((last, typed));
        match at.checked_add_signed(direction).filter(|to| *to <= last) {
            None => {
                self.recalled = (at < last).then_some((at, draft));
                Err(if direction < 0 { "No earlier line" } else { "No later line" }.into())
            }
            Some(to) if to == last => Ok(draft),
            Some(to) => {
                self.recalled = Some((to, draft));
                Ok(self.all[to].clone())
            }
        }
    }
}
