//! 見出しの名前。文書の中のリンクが指す。

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

/// 名前に残さない文字。GitHub が使っている規則 (html-pipeline の目次と github-slugger)。全角の記号と空白、絵文字も除く。
static DROPPED: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::unwrap_used, reason = "固定の式で、テストが通ることを確かめている")]
    Regex::new(r"[^\p{Alphabetic}\p{M}\p{Nd}\p{Pc}\- ]+").unwrap()
});

/// GitHub と同じ規則で作る。同じ見出しが 2 度目に出たら、番号を付ける。
///
/// 値は、その名前に付けた最後の番号。付けた名前も鍵にするので、`a-1` という見出しとも重ならない。
#[derive(Default)]
pub struct Slugs(HashMap<String, usize>);

impl Slugs {
    /// 名前に使える文字が無ければ `None`。
    pub fn next(&mut self, heading: &str) -> Option<String> {
        let lower = heading.to_lowercase();
        let base = DROPPED.replace_all(&lower, "").replace(' ', "-");
        if base.is_empty() {
            return None;
        }
        let mut last = self.0.get(&base).copied();
        let mut slug = base.clone();
        while let Some(number) = last.filter(|_| self.0.contains_key(&slug)) {
            last = Some(number + 1);
            slug = format!("{base}-{}", number + 1);
        }
        self.0.insert(slug.clone(), 0);
        self.0.insert(base, last.unwrap_or(0));
        Some(slug)
    }
}
