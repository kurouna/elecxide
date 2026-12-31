//! 返ったものを、本文に合うか確かめて、そのまま加えられる形にする。

use std::ops::Range;

use text::{Text, normalize_newlines};

use crate::{Brake, Input, Output};

type Edit = (Range<usize>, String);

/// 確かめた後の、本文の変え方。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// 前から順で、重ならない。中身の変わる所だけなので、同じ文字に置き換えただけのものは無い。
    pub edits: Vec<Edit>,
    /// 編集の後の本文での、カーソルの位置。動かさないなら `None`。本文を越えることがある。
    pub cursor: Option<usize>,
    pub mark: Option<usize>,
    pub message: Option<String>,
}

impl Output {
    /// `input` の本文に合わせる。1 つでも合わなければ、何も変えない。
    ///
    /// 大きな本文では時間が掛かるので、`brake` が引かれたらやめる。
    pub fn check(self, input: &Input, brake: &Brake) -> Result<Change, String> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let text = &input.text;
        let mut edits: Vec<(Edit, bool)> = Vec::with_capacity(self.edits.len());
        for edit in self.edits {
            let is_here = edit.range.is_none();
            let range = edit.range.unwrap_or_else(|| input.here());
            let is_edge = |at| text.floor(at) == at;
            if range.start > range.end || !is_edge(range.start) || !is_edge(range.end) {
                return Err(format!(
                    "An edit of {}..{} is outside the text or splits a character",
                    range.start, range.end
                ));
            }
            edits.push(((range, normalize_newlines(edit.text)), is_here));
        }
        edits.sort_by_key(|((range, _), _)| (range.start, range.end));
        if edits.windows(2).any(|w| w[0].0.0.end > w[1].0.0.start) {
            return Err("The edits overlap".into());
        }
        // 書いた文字の後ろに続けて打てる
        let after_here = edits.iter().rposition(|(_, is_here)| *is_here).map(|last| {
            let (before, ((here, with), _)) = (&edits[..last], &edits[last]);
            let removed: usize = before.iter().map(|((range, _), _)| range.len()).sum();
            let added: usize = before.iter().map(|((_, with), _)| with.len()).sum();
            here.start - removed + added + with.len()
        });
        let mut small = Vec::new();
        for (edit, _) in edits {
            small.extend(needed(text, edit, brake).ok_or("It was stopped")?);
        }
        let edits = small;
        let followed = (!edits.is_empty()).then(|| follow(text, &edits, input.cursor));
        let cursor = self.cursor.or(after_here).or(followed);
        Ok(Change { edits, cursor, mark: self.mark, message: self.message })
    }
}

/// 中身の変わる所だけにする。全文を書き直して返しても、ほかのペインとマークは、変わらない行に付いて動く。
/// `brake` が引かれたら、途中でも `None`。
fn needed(text: &Text, (range, with): Edit, brake: &Brake) -> Option<Vec<Edit>> {
    if brake.is_pulled() {
        return None;
    }
    let old = text.slice(range.clone());
    if !(old.contains('\n') && with.contains('\n')) {
        return Some(trimmed(range.start, &old, &with).into_iter().collect());
    }
    let changes = Text::from(&*old).difference_until(&with, &|| brake.is_pulled())?;
    let needed =
        changes.into_iter().filter_map(|d| trimmed(range.start + d.old.start, &old[d.old], &with[d.new]));
    Some(needed.collect())
}

/// 前と後ろの同じ文字を除く。残らなければ `None`。
fn trimmed(start: usize, old: &str, new: &str) -> Option<Edit> {
    let same = |pairs: &mut dyn Iterator<Item = (char, char)>| -> usize {
        pairs.take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum()
    };
    let head = same(&mut old.chars().zip(new.chars()));
    let (old, new) = (&old[head..], &new[head..]);
    let tail = same(&mut old.chars().rev().zip(new.chars().rev()));
    let (old, new) = (&old[..old.len() - tail], &new[..new.len() - tail]);
    (!old.is_empty() || !new.is_empty()).then(|| (start + head..start + head + old.len(), new.to_owned()))
}

/// 編集の後のカーソル。置き換えた範囲の中にいたなら、その中の同じ行と桁に残る。
fn follow(text: &Text, edits: &[Edit], cursor: usize) -> usize {
    let mut at = cursor;
    for (range, with) in edits.iter().take_while(|(range, _)| range.start <= cursor) {
        // ここまでの編集で、どれだけずれたか。縮むこともある
        let start = range.start + at - cursor;
        if cursor < range.end {
            return start + same_place(&text.slice(range.start..cursor), with);
        }
        at = at + with.len() - range.len();
    }
    at
}

/// `before` の終わりと同じ行と桁の、`with` の中での位置。
fn same_place(before: &str, with: &str) -> usize {
    let (line, column) =
        (before.matches('\n').count(), before.rsplit('\n').next().unwrap_or("").chars().count());
    let mut rest = with.split_inclusive('\n').skip(line);
    let Some(found) = rest.next() else { return with.len() };
    let start = with.len() - rest.map(str::len).sum::<usize>() - found.len();
    let found = found.trim_end_matches('\n');
    start + found.char_indices().nth(column).map_or(found.len(), |(at, _)| at)
}
