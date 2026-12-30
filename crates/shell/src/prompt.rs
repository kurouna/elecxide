//! AI の CLI へ送る文。

/// 指示と、選んだ文字を 1 つにする。どちらかしか無ければ、それだけを送る。`language` は言語の名前。
pub fn prompt(instruction: &str, region: &str, language: &str) -> String {
    let instruction = instruction.trim();
    if region.trim().is_empty() {
        return instruction.to_owned();
    }
    if instruction.is_empty() {
        return region.trim().to_owned();
    }
    let fence = fence(region);
    let end = if region.ends_with('\n') { "" } else { "\n" };
    format!("{instruction}\n\n{fence}{}\n{region}{end}{fence}\n", tag(language))
}

/// 中にある `` ` `` の並びより長い囲み。中身が囲みを閉じない。
fn fence(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    "`".repeat((longest + 1).max(3))
}

/// 囲みに付ける言語の名前。付けても役に立たないものと、囲みを壊すものは付けない。
fn tag(language: &str) -> String {
    let tag = language.to_lowercase();
    let is_fine = tag.chars().all(|c| c.is_ascii_alphanumeric() || "+#-".contains(c));
    if is_fine && tag != "text" { tag } else { String::new() }
}

/// `max` 文字より長いか。0 なら、いつも `false`。
pub fn is_over(text: &str, max: usize) -> bool {
    max > 0 && text.chars().nth(max).is_some()
}
