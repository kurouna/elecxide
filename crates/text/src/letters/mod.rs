//! 文字、語、文の切れ目と、文字の幅や種類。

pub(crate) mod boundary;
pub(crate) mod kana;
pub(crate) mod sentence;
pub(crate) mod width;
pub(crate) mod word;

/// 初めの `chars` 文字まで。切ったら、後ろに `…` を付けて、続きがあると分かるようにする。
pub fn shorten(s: &str, chars: usize) -> String {
    match s.char_indices().nth(chars) {
        Some((end, _)) => format!("{}…", &s[..end]),
        None => s.to_owned(),
    }
}
