//! 入っているフォルダを消さずに、別の所のパスを打つ。Emacs と同じく、`//`、`~/`、ドライブから、パスを始め直す。
//! 元: elecxzy `utils/pathUtils.ts`

use std::ops::Range;

/// 始め直すところ。`cut` までを `head` に替える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jump {
    pub cut: usize,
    pub head: String,
}

impl Jump {
    fn to(cut: usize) -> Self {
        Self { cut, head: String::new() }
    }
}

/// 今 `typed` に打ったか貼った文字で、パスを始め直すなら、そのところ。
///
/// 途中のフォルダを書き直しているときの `//` では、始め直さない。打っていない所まで消えてしまう。
pub fn jump(path: &str, typed: Range<usize>, is_windows: bool) -> Option<Jump> {
    if typed.is_empty() || typed.end != path.len() {
        return None;
    }
    // 貼ったものだけで行き先が決まるなら、中の `\\` は区切りを重ねて書いただけのもの。前のドライブとは関わりが無い
    let pasted = path[typed.start..].trim_start_matches([' ', '\t', '"']);
    if is_windows && is_whole(pasted) {
        let cut = path.len() - pasted.len();
        return (cut > 0).then(|| Jump::to(cut));
    }
    let all = [roots(path, is_windows), homes(path, is_windows), drives(path, is_windows)];
    let made = all.into_iter().flatten().filter(|(trigger, _)| trigger.end > typed.start);
    made.max_by_key(|(trigger, _)| trigger.start).map(|(_, jump)| jump)
}

/// 書き方のある所と、始め直すところ。いくつもあれば、終わりに近いもの。
type Found = Option<(Range<usize>, Jump)>;

fn is_separator(byte: u8, is_windows: bool) -> bool {
    byte == b'/' || is_windows && byte == b'\\'
}

/// `C:\` か `\\host`。区切りだけなら、まだそうとは言えない。
fn is_whole(path: &str) -> bool {
    let is_sep = |at: usize| path.as_bytes().get(at).map(|byte| is_separator(*byte, true));
    let is_far = (is_sep(0), is_sep(1), is_sep(2)) == (Some(true), Some(true), Some(false));
    is_far || drive(path).is_some() && is_sep(2) == Some(true)
}

fn drive(path: &str) -> Option<&str> {
    let bytes = path.as_bytes();
    (bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':').then(|| &path[..2])
}

/// 続いた区切り。Windows で頭にあるものは、ネットワークの上のパスの書き方。
fn roots(path: &str, is_windows: bool) -> Found {
    let is_sep = |at: &usize| is_separator(path.as_bytes()[*at], is_windows);
    let is_far = is_windows && path.len() > 1 && is_sep(&0) && is_sep(&1);
    let last = (1..path.len()).rev().find(|at| is_sep(at) && is_sep(&(at - 1)))?;
    let start = (0..last).rev().take_while(is_sep).last()?;
    let head = match drive(path).filter(|_| is_windows) {
        Some(drive) => format!("{drive}\\"),
        None if is_windows => "\\".into(),
        None => "/".into(),
    };
    (!is_far).then_some((start..last + 1, Jump { cut: last + 1, head }))
}

/// `/~/`。名前が `~` で始まるファイルと間違えないように、次の区切りまで待つ。
fn homes(path: &str, is_windows: bool) -> Found {
    let is_sep = |byte| is_separator(byte, is_windows);
    let found = path.as_bytes().windows(3).rposition(|w| is_sep(w[0]) && w[1] == b'~' && is_sep(w[2]))?;
    Some((found + 1..found + 3, Jump::to(found + 1)))
}

/// `D:\`。Windows の名前に `:` は使えないので、ファイル名の続きに打ったものも、始め直すところ。`\\?\C:\` は、全体で 1 つの書き方。
fn drives(path: &str, is_windows: bool) -> Found {
    let is_drive = |w: &[u8]| w[0].is_ascii_alphabetic() && w[1] == b':' && is_separator(w[2], true);
    let found = path.as_bytes().windows(3).rposition(is_drive).filter(|_| is_windows)?;
    let is_long = found == 4 && (path.starts_with(r"\\?\") || path.starts_with(r"\\.\"));
    (found > 0 && !is_long).then_some((found..found + 3, Jump::to(found)))
}
