//! Markdown の見出し。元: elecxzy `src/utils/outline/markdownOutlineParser.ts`

use std::ops::Range;

use style::Face;
use text::Text;

use super::{Symbol, nested, shown_name};

/// やめるように言われていないかを、この行数ごとに確かめる。
const LINES_BETWEEN_CHECKS: usize = 1024;
const KINDS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];

/// `cancelled` が真を返したら途中でやめて `None`。
pub(crate) fn outline(text: &Text, cancelled: &dyn Fn() -> bool) -> Option<Vec<Symbol>> {
    let mut found: Vec<(usize, usize, String)> = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    // すぐ上の、下線があれば見出しになる段落の行
    let mut above: Option<Range<usize>> = None;
    for line in front_matter(text)..text.line_count() {
        if line % LINES_BETWEEN_CHECKS == 0 && cancelled() {
            return None;
        }
        let at = text.line_range(line);
        let source = text.line(line);
        let source = source.trim_end();
        let before = above.take();
        if let Some((mark, count, rest)) = fence_of(source) {
            match fence {
                None => fence = Some((mark, count)),
                Some((open, least)) if mark == open && count >= least && rest.is_empty() => fence = None,
                Some(_) => {}
            }
        } else if fence.is_some() {
        } else if let Some((level, name)) = atx(source) {
            found.push((level, at.start, name));
        } else if let (Some(level), Some(title)) = (underline(source), &before) {
            found.push((level, title.start, shown_name(&text.slice(title.clone()))));
        } else if is_paragraph(source) {
            above = Some(at);
        }
    }
    let end_of = |i: usize| {
        let next = found[i + 1..].iter().find(|(level, ..)| *level <= found[i].0);
        next.map_or(text.len(), |(_, start, _)| *start)
    };
    let symbols = found.iter().enumerate().map(|(i, (level, start, name))| Symbol {
        name: name.clone(),
        kind: KINDS[level - 1],
        face: Face::Heading,
        range: *start..end_of(i),
        depth: 0,
    });
    Some(nested(symbols.collect()))
}

/// 本文の始まる行。先頭の `---` の間に YAML の項目があれば、その後。
fn front_matter(text: &Text) -> usize {
    if text.line(0).trim_end() != "---" {
        return 0;
    }
    let mut has_key = false;
    for line in 1..text.line_count() {
        let source = text.line(line);
        let source = source.trim_end();
        if matches!(source, "---" | "...") {
            return if has_key { line + 1 } else { 0 };
        }
        let is_key = source.split_once(':').is_some_and(|(key, rest)| {
            !key.is_empty()
                && key.chars().all(|c| c.is_alphanumeric() || "_-.\"' ".contains(c))
                && (rest.is_empty() || rest.starts_with(' '))
        });
        let continues = source.is_empty() || source.starts_with([' ', '\t', '#', '-']);
        if !is_key && !continues {
            return 0;
        }
        has_key |= is_key && !source.starts_with([' ', '\t', '#', '-']);
    }
    0
}

/// 字下げは 3 つまで。それより深ければコード。
fn unindented(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(' ');
    (line.len() - rest.len() <= 3 && !rest.starts_with('\t')).then_some(rest)
}

/// 囲みの文字、その数、残り。
fn fence_of(line: &str) -> Option<(char, usize, &str)> {
    let line = unindented(line)?;
    let mark = line.chars().next().filter(|c| "`~".contains(*c))?;
    let rest = line.trim_start_matches(mark);
    let count = line.len() - rest.len();
    // 1 行の中で閉じるものは、囲みではない
    (count >= 3 && !(mark == '`' && rest.contains('`'))).then_some((mark, count, rest.trim()))
}

fn atx(line: &str) -> Option<(usize, String)> {
    let line = unindented(line)?;
    let rest = line.trim_start_matches('#');
    let level = line.len() - rest.len();
    if !(1..=KINDS.len()).contains(&level) || !rest.starts_with([' ', '\t']) {
        return None;
    }
    // 空白に続く `#` の並びだけが閉じ。`C#` の `#` は残す
    let name = rest.trim();
    let open = name.trim_end_matches('#');
    let name = if open.is_empty() || open.ends_with([' ', '\t']) { open } else { name };
    let name = shown_name(name);
    (!name.is_empty()).then_some((level, name))
}

fn underline(line: &str) -> Option<usize> {
    let line = unindented(line)?;
    let is_all = |mark: char| !line.is_empty() && line.chars().all(|c| c == mark);
    if is_all('=') {
        Some(1)
    } else if is_all('-') {
        Some(2)
    } else {
        None
    }
}

/// 表・リスト・引用・水平線・コードは、下に線があっても見出しではない。
fn is_paragraph(line: &str) -> bool {
    let Some(line) = unindented(line).filter(|l| !l.is_empty()) else { return false };
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let is_numbered = digits.len() < line.len() && digits.starts_with(['.', ')']);
    let is_item = ["- ", "* ", "+ ", ">", "|", "<", "---", "***", "___"].iter().any(|s| line.starts_with(s));
    !is_item && !is_numbered
}
