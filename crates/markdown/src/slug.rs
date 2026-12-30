//! 見出しの名前。文書の中のリンクが指す。

use std::collections::HashMap;

/// GitHub と同じ規則で作る。同じ見出しが 2 度目に出たら、番号を付ける。
#[derive(Default)]
pub struct Slugs(HashMap<String, usize>);

impl Slugs {
    pub fn next(&mut self, heading: &str) -> String {
        let is_kept = |c: &char| !c.is_ascii_punctuation() || matches!(c, '-' | '_');
        let lower = heading.trim().to_lowercase();
        let slug: String =
            lower.chars().filter(is_kept).map(|c| if c.is_whitespace() { '-' } else { c }).collect();
        let seen = self.0.entry(slug.clone()).or_default();
        *seen += 1;
        if *seen == 1 { slug } else { format!("{slug}-{}", *seen - 1) }
    }
}
