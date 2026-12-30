//! 差分を行ごとに読む。

/// 差分の 1 行の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// `@@` の行。
    Place,
    Context,
    Added,
    Removed,
    /// `Binary files differ` など、本文ではない知らせ。
    Note,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiffLine<'a> {
    pub kind: LineKind,
    /// 見せる文字。行頭の印も含む。
    pub text: &'a str,
    /// 新しい側での行。0 から。消えた行は、その続きの行。
    pub line: Option<usize>,
}

/// 1 つのファイルの差分。ファイルの名前などの、前置きは省く。
pub fn diff_lines(output: &str) -> impl Iterator<Item = DiffLine<'_>> {
    /// 前置きのうち、伝えることのあるもの。
    const TOLD: &[&str] = &["Binary files", "old mode", "new mode", "rename from", "rename to"];
    let mut next = None;
    output.lines().filter_map(move |text| {
        let note = |text| DiffLine { kind: LineKind::Note, text, line: None };
        // 競合の途中の差分は `@@@` で始まり、印も 2 文字になる。行は数えず、そのまま見せる
        if text.starts_with("@@") {
            next = start_of(text);
            return Some(DiffLine { kind: LineKind::Place, text, line: next });
        }
        let Some(line) = next else {
            return TOLD.iter().any(|t| text.starts_with(t)).then(|| note(text));
        };
        let (kind, steps) = match text.as_bytes().first() {
            Some(b'+') => (LineKind::Added, 1),
            Some(b'-') => (LineKind::Removed, 0),
            Some(b'\\') => return Some(note(text)),
            _ => (LineKind::Context, 1),
        };
        next = Some(line + steps);
        Some(DiffLine { kind, text, line: Some(line) })
    })
}

/// `@@ -1,2 +3,4 @@` の 3。0 から数え直す。
fn start_of(place: &str) -> Option<usize> {
    let new = place.split(' ').find_map(|part| part.strip_prefix('+'))?;
    let line: usize = new.split(',').next()?.parse().ok()?;
    Some(line.saturating_sub(1))
}
