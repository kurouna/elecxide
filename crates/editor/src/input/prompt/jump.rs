//! 入っているフォルダを消さずに、別の所のパスを打つ。Emacs と同じく、`//`、`~/`、ドライブから、パスを始め直す。
//! 元: elecxzy `utils/pathUtils.ts`

use std::ops::Range;

/// 始め直すところ。`kept` だけを残し、その前に `head` を付ける。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jump {
    pub kept: Range<usize>,
    pub head: String,
}

impl Jump {
    fn to(kept: Range<usize>) -> Self {
        Self { kept, head: String::new() }
    }
}

/// 今 `typed` に打ったか貼った文字で、パスを始め直すなら、そのところ。
///
/// 途中のフォルダを書き直しているときの `//` では、始め直さない。打っていない所まで消えてしまう。
pub fn jump(path: &str, typed: Range<usize>, is_windows: bool) -> Option<Jump> {
    if typed.is_empty() || typed.end != path.len() {
        return None;
    }
    // 貼ったものだけで行き先が決まるなら、中の `//` は区切りを重ねて書いただけのもの。前のフォルダとは関わりが無い
    let pasted = unquoted(path, typed.start, is_windows);
    let is_fresh = path.as_bytes()[..typed.start].last().is_none_or(|byte| is_separator(*byte, is_windows));
    if is_whole(&path[pasted.clone()], is_windows, is_fresh) {
        return (pasted != (0..path.len())).then(|| Jump::to(pasted));
    }
    let all = [roots(path, is_windows), homes(path, is_windows), drives(path, is_windows)];
    let made = all.into_iter().flatten().filter(|(trigger, _)| trigger.end > typed.start);
    made.max_by_key(|(trigger, _)| trigger.start).map(|(_, jump)| jump)
}

/// `from` から後の、頭の空白を除いた所。エクスプローラーの「パスのコピー」が付ける引用符も除く。Windows の名前には使えない文字。
fn unquoted(path: &str, from: usize, is_windows: bool) -> Range<usize> {
    const BLANK: [char; 2] = [' ', '\t'];
    let text = path[from..].trim_start_matches(BLANK);
    let quoted = text.strip_prefix('"').filter(|_| is_windows);
    let inside = quoted.map_or(text, |text| text.trim_end_matches(BLANK).trim_end_matches('"'));
    let start = path.len() - quoted.unwrap_or(text).len();
    start..start + inside.len()
}

/// 書き方のある所と、始め直すところ。いくつもあれば、終わりに近いもの。
type Found = Option<(Range<usize>, Jump)>;

fn is_separator(byte: u8, is_windows: bool) -> bool {
    byte == b'/' || is_windows && byte == b'\\'
}

/// 前に何があっても、これだけで行き先の決まる書き方か。
///
/// 名前の続きにも書けるもの (Windows でない `/` と、`~`) は、区切りの後で始まる (`is_fresh`) ときだけ。
/// 区切りだけでは、まだどれとも言えない。
fn is_whole(path: &str, is_windows: bool, is_fresh: bool) -> bool {
    let is_sep = |at: usize| path.as_bytes().get(at).map(|byte| is_separator(*byte, is_windows));
    let is_home = is_fresh && path.starts_with('~') && is_sep(1) == Some(true);
    is_home
        || if is_windows {
            let is_far = (is_sep(0), is_sep(1), is_sep(2)) == (Some(true), Some(true), Some(false));
            is_far || drive(path).is_some() && is_sep(2) == Some(true)
        } else {
            is_fresh && (is_sep(0), is_sep(1)) == (Some(true), Some(false))
        }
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
    (!is_far).then_some((start..last + 1, Jump { kept: last + 1..path.len(), head }))
}

/// `/~/`。名前が `~` で始まるファイルと間違えないように、次の区切りまで待つ。
fn homes(path: &str, is_windows: bool) -> Found {
    let is_sep = |byte| is_separator(byte, is_windows);
    let found = path.as_bytes().windows(3).rposition(|w| is_sep(w[0]) && w[1] == b'~' && is_sep(w[2]))?;
    Some((found + 1..found + 3, Jump::to(found + 1..path.len())))
}

/// `D:\`。Windows の名前に `:` は使えないので、ファイル名の続きに打ったものも、始め直すところ。`\\?\C:\` は、全体で 1 つの書き方。
fn drives(path: &str, is_windows: bool) -> Found {
    let is_drive = |w: &[u8]| w[0].is_ascii_alphabetic() && w[1] == b':' && is_separator(w[2], true);
    let found = path.as_bytes().windows(3).rposition(is_drive).filter(|_| is_windows)?;
    let is_long = found == 4 && (path.starts_with(r"\\?\") || path.starts_with(r"\\.\"));
    (found > 0 && !is_long).then_some((found..found + 3, Jump::to(found..path.len())))
}
