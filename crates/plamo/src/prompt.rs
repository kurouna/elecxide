//! PLaMo 3 Translate に渡す文字列。
//!
//! 根拠は公開されているものだけ。`pfnet/plamo-3-translate-*` のモデルカードと、GGUF に入っている
//! チャットテンプレート。後者が組み立てるものと一致することは、本物のサーバーで確かめる。

use translate::{Passage, Style};

const TAG: &str = "<|plamo:tag|>";
const MESSAGE: &str = "<|plamo:msg|>";
const KEY: &str = "<|plamo:key|>";
const VALUE: &str = "<|plamo:val|>";

/// 訳文の終わり。次の区切りか、次の文書の始まり。
pub const STOPS: [&str; 2] = [TAG, "<|plamo:bos|>"];

/// 特別な綴りの始まり。`<` の後ろに見えない文字を挟むと、ただの文字になる。
const OPENING: &str = "|plamo:";
const JOINER: char = '\u{2060}';

/// 訳させる文字列。続きに訳文を書かせる。始まりの印は付けない。サーバーが足す。
pub struct Prompt(pub String);

impl Prompt {
    /// `with_history` でなければ、前の片を添えない。
    pub fn new(passage: &Passage<'_>, with_history: bool) -> Self {
        let output = format!("{TAG}output{KEY}lang{VALUE}{}", passage.target.code);
        let mut out = format!("{TAG}dataset{MESSAGE}translation");
        for (source, translated) in passage.history.iter().filter(|_| with_history) {
            out += &format!("{TAG}input{MESSAGE}{}", shield(source));
            out += &format!("{output}{MESSAGE}{}", shield(translated));
        }
        out += &format!("{TAG}input{MESSAGE}{}{output}", shield(passage.text));
        if let Some(style) = passage.style {
            out += &format!("{KEY}form{VALUE}{}", style_name(style));
        }
        Self(out + MESSAGE)
    }
}

fn style_name(style: Style) -> &'static str {
    match style {
        Style::Polite => "polite",
        Style::Plain => "plain",
    }
}

/// 特別な綴りを崩す。サーバーは、文の中の綴りも区切りとして読む。
///
/// 初めから挟まっていても 1 つ足すので、`unshield` で 1 つ取れば、必ず元に戻る。
fn shield(text: &str) -> String {
    rewrite(text, |joiners, out| {
        out.push_str(joiners);
        out.push(JOINER);
    })
}

/// `shield` で足した分を取る。訳文に写されたものを、元の綴りに戻す。
fn unshield(text: &str) -> String {
    rewrite(text, |joiners, out| out.push_str(joiners.strip_prefix(JOINER).unwrap_or(joiners)))
}

/// 細切れに届く訳文を、届いたそばから元の綴りに戻す。綴りの途中かもしれない終わりは、続きが届くまで持っておく。
#[derive(Debug, Default)]
pub struct Unshield {
    rest: String,
}

impl Unshield {
    pub fn take(&mut self, text: &str) -> String {
        self.rest += text;
        let is_open = |at: &usize| {
            let after = self.rest[at + 1..].trim_start_matches(JOINER);
            after.len() < OPENING.len() && OPENING.starts_with(after)
        };
        let end = self.rest.rfind('<').filter(is_open).unwrap_or(self.rest.len());
        let rest = self.rest.split_off(end);
        unshield(&std::mem::replace(&mut self.rest, rest))
    }

    /// もう続きは来ない。
    pub fn finish(&mut self) -> String {
        unshield(&std::mem::take(&mut self.rest))
    }
}

/// `<` と `|plamo:` の間の、見えない文字の並びを書き換える。
fn rewrite(text: &str, mut between: impl FnMut(&str, &mut String)) -> String {
    let mut out = String::with_capacity(text.len());
    let mut parts = text.split('<');
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        out.push('<');
        let rest = part.trim_start_matches(JOINER);
        if rest.starts_with(OPENING) {
            between(&part[..part.len() - rest.len()], &mut out);
            out.push_str(rest);
        } else {
            out.push_str(part);
        }
    }
    out
}
