//! 本文の中の、別の言語の所。

use constants::syntax::INNER_BYTES;
use style::Face;
use syntax::Document;

fn read(language: &str, source: &str) -> Document {
    let mut document = Document::new(language).expect("language");
    assert!(document.update(source.into(), None, &|| false));
    document
}

fn faces(language: &str, source: &str) -> Vec<(String, Face)> {
    let faces = read(language, source).faces(0..source.len());
    faces.into_iter().map(|(range, face)| (source[range].to_owned(), face)).collect()
}

/// 引用の 2 行目からの `>` は、中の文に入らない。
#[test]
fn a_sentence_goes_on_over_the_marks_of_a_quote() {
    let found = faces("Markdown", "> a *b\n> c* d\n");
    assert!(found.contains(&("*b\n> c*".into(), Face::Emphasis)), "{found:?}");
    assert_eq!(found.iter().filter(|(word, face)| word == "> " && *face == Face::Punctuation).count(), 2);
}

/// 範囲の外は解析しない。長い文書でも、見えている所の分だけで済む。
#[test]
fn only_the_asked_places_are_read() {
    let source = "a *b* c\n\n".repeat(2000);
    let found = read("Markdown", &source).faces(9000..9100);
    assert!(!found.is_empty());
    assert!(found.iter().all(|(range, _)| range.end > 8900 && range.start < 9200), "{found:?}");
    let source = "<script>\nlet a = 1;\n</script>\n<style>a { top: 0 }</style>";
    let at = source.find("let").expect("let");
    let found = read("HTML", source).faces(at..at + 3);
    assert!(found.contains(&(at..at + 3, Face::Keyword)), "{found:?}");
    assert!(found.iter().all(|(range, _)| range.start < at + 4), "{found:?}");
}

/// 求めるたびに解析するので、大きいスクリプトには色を付けない。外の色は付く。
#[test]
fn a_huge_script_stays_plain() {
    let of = |script: &str| faces("HTML", &format!("<script>{script}</script>"));
    let line = "let a = 1;\n";
    let has_keyword = |found: &[(String, Face)]| found.iter().any(|(_, face)| *face == Face::Keyword);
    assert!(has_keyword(&of(line)));
    let huge = of(&line.repeat(INNER_BYTES / line.len() + 1));
    assert!(!has_keyword(&huge));
    assert!(huge.contains(&("script".into(), Face::Tag)));
}

/// ほかの言語の中にだけ現れるものは、選べない。
#[test]
fn a_part_of_a_language_is_not_a_language() {
    assert!(Document::new("Markdown inline").is_none());
    assert!(!syntax::has_colors("Markdown inline") && syntax::has_colors("Markdown"));
}
