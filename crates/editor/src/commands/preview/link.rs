//! リンクの行き先。

use std::path::{Path, PathBuf};

use crate::environment::paths;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// 同じ文書の中の名前。
    Anchor(String),
    /// OS の標準のブラウザに任せるもの。
    Outside(String),
    File(PathBuf),
}

/// OS に渡してよいもの。ほかのものは、プログラムを動かすことがある。
const OUTSIDE: &[&str] = &["http", "https", "mailto", "tel"];

/// この PC。作っているものを試す所なので、証明書は無い。
const LOOPBACK: &[&str] = &["localhost", "127.0.0.1", "[::1]"];

/// `dir` は、元のファイルのあるフォルダ。行き先が決められないか、開いてはならないなら `None`。
pub(super) fn resolve(link: &str, dir: Option<&Path>) -> Option<Target> {
    if link.is_empty() || link.chars().any(char::is_control) {
        return None;
    }
    if let Some(name) = link.strip_prefix('#') {
        return Some(Target::Anchor(decode(name)));
    }
    let path = match scheme(link) {
        Some(scheme) if OUTSIDE.iter().any(|s| s.eq_ignore_ascii_case(scheme)) => {
            return Some(Target::Outside(link.to_owned()));
        }
        Some(scheme) if scheme.eq_ignore_ascii_case("file") => {
            // `file:///C:/a` は `C:/a`、`file:///a` は `/a`。ホストの名前のあるものは、ほかの PC を指す
            let path = link[scheme.len() + 1..].strip_prefix("///")?;
            if scheme_or_drive(path) { path.to_owned() } else { format!("/{path}") }
        }
        Some(_) => return None,
        None => link.to_owned(),
    };
    let path = decode(path.split(['#', '?']).next().unwrap_or_default());
    // リンクを押しただけで、ほかの PC に名乗らせない
    if path.is_empty() || paths::is_network(&path) {
        return None;
    }
    let path = Path::new(&path);
    let path = if path.is_absolute() { path.to_owned() } else { paths::join(dir?, path) };
    let is_far = paths::is_network(&path) && !dir.is_some_and(paths::is_network);
    (!is_far).then(|| Target::File(paths::clean(&path)))
}

/// 文書に書かれたリンクが指す、手元のファイル。ほかの PC を指すものは `None`。
pub fn linked_file(link: &str, dir: Option<&Path>) -> Option<PathBuf> {
    match resolve(link, dir)? {
        Target::File(path) => Some(path),
        Target::Anchor(_) | Target::Outside(_) => None,
    }
}

/// 打った行き先を、ブラウザに渡せる形にする。書き方が足りなければ補い、ウェブのものでなければ `None`。
pub(super) fn web_address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let host_of = |rest: &str| rest.split(['/', '?', '#']).next().unwrap_or_default().to_owned();
    let has_place = |host: &str| !host.is_empty() && !host.starts_with(':') && !host.contains('\\');
    if typed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    // `a.com/?next=https://b.com` の前半は、種類の名前ではない
    if let Some((name, rest)) = typed.split_once("://").filter(|(name, _)| scheme(typed) == Some(name)) {
        let is_web = ["http", "https"].iter().any(|s| s.eq_ignore_ascii_case(name));
        return (is_web && has_place(&host_of(rest))).then(|| typed.to_owned());
    }
    let host = host_of(typed);
    let name = match host.split_once(':') {
        // `[::1]:3000`
        _ if host.starts_with('[') => &host[..=host.find(']')?],
        // `mailto:…` や `C:…` の後ろは、ポートの番号ではない。`javascript:1` は、名前がホストに見えない
        Some((name, port)) => {
            let is_port = !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit());
            let is_host = name.contains('.') || name.eq_ignore_ascii_case("localhost");
            (is_port && is_host).then_some(name)?
        }
        None => &host,
    };
    let is_here = LOOPBACK.iter().any(|here| here.eq_ignore_ascii_case(name));
    has_place(&host).then(|| format!("{}://{typed}", if is_here { "http" } else { "https" }))
}

/// `:` の前の、行き先の種類。1 文字なら、ドライブの名前。
fn scheme(link: &str) -> Option<&str> {
    let (name, _) = link.split_once(':')?;
    let is_name = name.len() > 1
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    is_name.then_some(name)
}

fn scheme_or_drive(path: &str) -> bool {
    path.as_bytes().get(1) == Some(&b':')
}

/// `%E6` のような形を元に戻す。戻すと文字にならないなら、そのまま。
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |at: usize| char::from(*bytes.get(at)?).to_digit(16);
        let byte = (bytes[i] == b'%').then(|| Some(hex(i + 1)? * 16 + hex(i + 2)?)).flatten();
        match byte {
            Some(byte) => {
                out.push(byte as u8);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}
