//! 1 度だけ動かしたプログラムの結果と、その見せ方。

use constants::shell::ECHO_MAX_CHARS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// 終了の番号。ほかから止められていれば `None`。
    Exited(Option<i32>),
    /// そのプログラムが無かった。
    NotFound,
    /// 待つ時間を過ぎたので、終わらせた。
    TimedOut,
    /// 使う人がやめた。
    Stopped,
}

/// 動かした結果。途中で終わらせても、そこまでの出力がある。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    pub output: String,
    pub errors: String,
    pub end: End,
    /// 出力が多すぎて、途中から捨てた。
    pub is_cut: bool,
}

/// エラー出力を、出力に続けるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Errors {
    Always,
    /// うまくいった時は捨てる。進み具合をエラー出力に書くプログラム用。
    OnFailure,
}

/// 結果の見せ方。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub echo: Option<String>,
    /// バッファに出す本文。
    pub text: Option<String>,
}

impl Ran {
    pub fn text(&self, errors: Errors) -> String {
        let is_fine = self.end == End::Exited(Some(0)) && !self.output.trim().is_empty();
        if errors == Errors::OnFailure && is_fine {
            return self.output.clone();
        }
        // エラーの頭が、出力の最後の行に続かないようにする
        let is_open = !self.output.is_empty() && !self.output.ends_with('\n') && !self.errors.is_empty();
        [self.output.as_str(), if is_open { "\n" } else { "" }, &self.errors].concat()
    }

    /// 使う人の本文に入れてよい結果か。途中までの答えや失敗の知らせで、本文を失わせない。
    pub fn is_whole(&self) -> bool {
        self.end == End::Exited(Some(0)) && !self.is_cut
    }

    /// 1 行ならエコー行に、長ければバッファに出す。`name` は動かしたもの、`seconds` は待つ時間。
    pub fn show(&self, name: &str, errors: Errors, seconds: usize) -> Shown {
        let text = self.text(errors);
        let text = text.trim_end();
        let code = self.failure();
        let mut notes = Vec::new();
        match self.end {
            End::Stopped => return Shown { echo: Some("Canceled".into()), text: None },
            End::TimedOut => notes.push(format!("[Command timed out after {seconds} sec]")),
            End::Exited(_) | End::NotFound => {}
        }
        if self.is_cut {
            notes.push("[Output truncated]".into());
        }
        if text.is_empty() {
            let nothing = || match code {
                Some(code) => format!("({name} failed with code {code})"),
                None => format!("({name} succeeded with no output)"),
            };
            return Shown {
                echo: Some(self.notice(name, seconds).filter(|_| code.is_none()).unwrap_or_else(nothing)),
                text: None,
            };
        }
        // `ver` のように、空の行から始めるものがある
        let line = text.trim_start_matches(['\r', '\n']);
        if notes.is_empty() && !line.contains('\n') && line.chars().count() <= ECHO_MAX_CHARS {
            let echo = code.map_or_else(|| line.to_owned(), |code| format!("{line} (exit {code})"));
            return Shown { echo: Some(echo), text: None };
        }
        let notes = if notes.is_empty() { String::new() } else { format!("\n\n{}", notes.join("\n")) };
        Shown { echo: self.notice(name, seconds), text: Some(format!("{text}{notes}\n")) }
    }

    /// 出力の本文とは別に、伝えておくこと。
    pub fn notice(&self, name: &str, seconds: usize) -> Option<String> {
        match self.end {
            End::Stopped => Some("Canceled".into()),
            End::TimedOut => Some(format!("{name} timed out after {seconds} sec")),
            End::NotFound => Some("Command not found".into()),
            End::Exited(_) if self.is_cut => Some(format!("{name}: output truncated")),
            End::Exited(_) => self.failure().map(|code| format!("{name} exited with code {code}")),
        }
    }

    fn failure(&self) -> Option<i32> {
        match self.end {
            End::Exited(code) => code.filter(|code| *code != 0),
            _ => None,
        }
    }
}
