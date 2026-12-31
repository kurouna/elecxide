//! 候補の絞り込み。

use text::{Pattern, is_case_sensitive};

/// 空白で区切った語をすべて含む候補。最初の語で始まるものを先に並べる。
pub fn filter<'a>(all: impl IntoIterator<Item = &'a str>, input: &str) -> Vec<&'a str> {
    let needle = input.to_lowercase();
    let mut terms = needle.split_whitespace().peekable();
    let first = terms.peek().copied().unwrap_or_default();
    let terms: Vec<_> = terms.collect();
    let (mut head, tail): (Vec<_>, Vec<_>) = all
        .into_iter()
        .filter(|c| {
            let c = c.to_lowercase();
            terms.iter().all(|t| c.contains(t))
        })
        .partition(|c| c.to_lowercase().starts_with(first));
    head.extend(tail);
    head
}

/// 最近使ったものを、新しい順で先に。ほかは元の並びのまま。
pub fn recent_first(all: &mut [&str], recent: &[String]) {
    all.sort_by_cached_key(|name| recent.iter().position(|used| used == name).unwrap_or(usize::MAX));
}

/// 空白で区切った語をすべて含むもの。元の並びのまま。大文字を打ったときだけ、大文字と小文字を区別する。
pub(crate) fn narrow<'a>(
    all: impl Iterator<Item = &'a str>,
    typed: &str,
    case_sensitive: bool,
) -> impl Iterator<Item = &'a str> {
    let is_sensitive = is_case_sensitive(typed, case_sensitive);
    let words: Vec<_> = typed.split_whitespace().map(|w| Pattern::literal(w, is_sensitive)).collect();
    all.filter(move |c| words.iter().all(|w| w.matches_in(c).next().is_some()))
}

/// Tab で補える共通の部分。今の入力より伸びなければ `None`。
pub fn common_prefix(candidates: &[&str], input: &str) -> Option<String> {
    let needle = input.trim().to_lowercase();
    if let [only] = candidates {
        return (*only != input).then(|| (*only).to_owned());
    }
    let mut prefixed = candidates.iter().filter(|c| c.to_lowercase().starts_with(&needle));
    let first = *prefixed.next()?;
    let common = prefixed.fold(first, |common, c| {
        let end = common.char_indices().zip(c.chars()).find(|((_, a), b)| a != b).map(|((i, _), _)| i);
        &common[..end.unwrap_or(common.len().min(c.len()))]
    });
    (common.len() > needle.len()).then(|| common.to_owned())
}

/// 確定した入力を候補の 1 つに決める。ちょうど同じ名前か、1 つに絞れていればそれ。
pub fn resolve<'a>(
    all: impl IntoIterator<Item = &'a str> + Clone,
    input: &str,
) -> Result<&'a str, &'static str> {
    let wanted = input.trim();
    if let Some(exact) = all.clone().into_iter().find(|c| c.eq_ignore_ascii_case(wanted)) {
        return Ok(exact);
    }
    match filter(all, input)[..] {
        [] => Err("[No match]"),
        [only] => Ok(only),
        _ => Err("[Not unique]"),
    }
}
