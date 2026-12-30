/// 元のファイルの改行。本文の中では常に LF にそろえ、保存するときに戻す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
        }
    }

    /// 本文の改行。改行が 1 つも無ければ `None`。CRLF が 1 つでもあれば CRLF、CR だけなら CR。
    pub fn detect(s: &str) -> Option<Self> {
        let bytes = s.as_bytes();
        let mut lone_cr = false;
        for at in memchr::memchr_iter(b'\r', bytes) {
            if bytes.get(at + 1) == Some(&b'\n') {
                return Some(Self::CrLf);
            }
            lone_cr = true;
        }
        if memchr::memchr(b'\n', bytes).is_some() { Some(Self::Lf) } else { lone_cr.then_some(Self::Cr) }
    }

    /// 違う改行が混ざっている。そろえて保存すると、触っていない行も変わる。
    pub fn is_mixed(s: &str) -> bool {
        let bytes = s.as_bytes();
        let feeds = memchr::memchr_iter(b'\n', bytes).count();
        let returns = memchr::memchr_iter(b'\r', bytes);
        let (mut pairs, mut total) = (0, 0);
        for at in returns {
            total += 1;
            pairs += usize::from(bytes.get(at + 1) == Some(&b'\n'));
        }
        // CRLF だけ、LF だけ、CR だけの、どれでもない
        !(feeds == pairs && total == pairs || total == 0 || feeds == 0)
    }
}

/// CRLF と CR を LF にそろえる。CR が無ければ、写しを作らずそのまま返す。
pub fn normalize_newlines(s: String) -> String {
    let Some(first) = memchr::memchr(b'\r', s.as_bytes()) else { return s };
    let mut out = String::with_capacity(s.len());
    out.push_str(&s[..first]);
    let mut rest = &s[first..];
    while let Some(at) = memchr::memchr(b'\r', rest.as_bytes()) {
        out.push_str(&rest[..at]);
        out.push('\n');
        rest = &rest[at + 1..];
        rest = rest.strip_prefix('\n').unwrap_or(rest);
    }
    out.push_str(rest);
    out
}
