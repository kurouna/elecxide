//! 印を付けずに書いたアドレスを、リンクにする。

use std::ops::Range;
use std::sync::LazyLock;

use document::Rich;
use regex::Regex;
use style::Face;

/// GitHub は日本語の文字もアドレスに含める。それでは「（https://a.jp）」の括弧まで入るので、全角の約物で終える。
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    let pattern =
        r"(?i)(?:https?://|www\.)[a-z0-9][^\s<>、。，．・（）「」『』【】［］｛｝〈〉《》！？；：“”…]*";
    Regex::new(pattern).expect("a valid pattern")
});

/// リンクとコードの中には触らない。
pub fn link(rich: &mut Rich) {
    let codes = rich.spans.iter().filter(|(_, face)| *face == Face::Code).map(|(at, _)| at.clone());
    let mut taken: Vec<_> = rich.links.iter().map(|(at, _)| at.clone()).chain(codes).collect();
    taken.sort_by_key(|at| at.start);
    let mut taken = taken.into_iter().peekable();
    let mut found = Vec::new();
    for address in ADDRESS.find_iter(&rich.text) {
        let at = address.start()..address.start() + trimmed(address.as_str());
        while taken.next_if(|other| other.end <= at.start).is_some() {}
        let is_free = taken.peek().is_none_or(|other| at.end <= other.start);
        let before = rich.text[..at.start].chars().next_back();
        // `xhttps://` は、ほかの名前の続き
        if is_free && before.is_none_or(|c| !c.is_ascii_alphanumeric() && !"/.@-_".contains(c)) {
            found.push(at);
        }
    }
    if found.is_empty() {
        return;
    }
    let target = |at: &Range<usize>| match &rich.text[at.clone()] {
        bare if bare.as_bytes()[..4].eq_ignore_ascii_case(b"www.") => format!("http://{bare}"),
        whole => whole.to_owned(),
    };
    rich.links.extend(found.iter().map(|at| (at.clone(), target(at))).collect::<Vec<_>>());
    rich.links.sort_by_key(|(at, _)| at.start);
    rich.spans.extend(found.into_iter().map(|at| (at, Face::Link)));
}

/// 文の終わりの約物と、中で始まっていない閉じ括弧を除いた長さ。
fn trimmed(address: &str) -> usize {
    let count = |c| address.matches(c).count();
    let mut extra = count(')').saturating_sub(count('('));
    let is_end = |c: char| match c {
        ')' if extra > 0 => {
            extra -= 1;
            true
        }
        _ => "?!.,:;*_~'\"]".contains(c),
    };
    address.trim_end_matches(is_end).len()
}
