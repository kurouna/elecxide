//! 日時の書式。`YYYY YY MM M DD D HH H hh h mm m ss s a` を置き換え、`[...]` の中はそのまま出す。

/// その土地の時刻。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct DateTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millisecond: u16,
}

/// 長いものから試す。
const TOKENS: &[&str] =
    &["YYYY", "YY", "MM", "DD", "HH", "hh", "mm", "ss", "M", "D", "H", "h", "m", "s", "a"];

pub fn format_datetime(at: &DateTime, format: &str) -> String {
    let mut out = String::new();
    let mut rest = format;
    while let Some(c) = rest.chars().next() {
        if let Some((literal, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            out.push_str(literal);
            rest = after;
        } else if let Some(token) = TOKENS.iter().find(|t| rest.starts_with(**t)) {
            out.push_str(&expand(at, token));
            rest = &rest[token.len()..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn expand(at: &DateTime, token: &str) -> String {
    let hour12 = match at.hour % 12 {
        0 => 12,
        hour => hour,
    };
    let n = match token.as_bytes()[0] {
        b'Y' if token.len() == 4 => return at.year.to_string(),
        b'Y' => return format!("{:02}", at.year.rem_euclid(100)),
        b'a' => return if at.hour >= 12 { "PM" } else { "AM" }.into(),
        b'M' => at.month,
        b'D' => at.day,
        b'H' => at.hour,
        b'h' => hour12,
        b'm' => at.minute,
        _ => at.second,
    };
    if token.len() == 2 { format!("{n:02}") } else { n.to_string() }
}
