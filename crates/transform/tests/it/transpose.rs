//! 元: elecxzy `keybinds/EmacsCommands.transpose.test.ts`

use text::Text;
use transform::{Edits, transpose_paragraphs, transpose_sentences};

use crate::apply;

fn run(marked: &str, how: fn(&Text, usize) -> Option<(Edits, usize)>) -> Option<String> {
    let at = marked.find('|').expect("a cursor");
    let source = marked.replacen('|', "", 1);
    let (edits, end) = how(&Text::from(source.as_str()), at)?;
    let mut done = apply(&source, &edits);
    done.insert(end, '|');
    Some(done)
}

#[test]
fn sentences() {
    let run = |marked: &str| run(marked, transpose_sentences);
    assert_eq!(run("One. Tw|o. Three.").as_deref(), Some("Two. One.| Three."));
    assert_eq!(run("一つ。二|つ。三つ。").as_deref(), Some("二つ。一つ。|三つ。"));
    assert_eq!(run("One. Tw|o.  ").as_deref(), Some("Two. One.|  "), "末尾の空白は動かない");
    assert_eq!(run("On|e. Two."), None);
}

#[test]
fn paragraphs() {
    let run = |marked: &str| run(marked, transpose_paragraphs);
    assert_eq!(run("a\nb\n\n\nc|\nd\n\ne").as_deref(), Some("c\nd\n\n\na\nb|\n\ne"));
    assert_eq!(run("a\n\nb\n|\nc").as_deref(), Some("b\n\na|\n\nc"), "空行の上なら前の段落");
    assert_eq!(run("a|\n\nb"), None);
}
