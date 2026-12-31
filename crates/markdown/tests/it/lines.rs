//! 元の本文の行。一緒に送るのに使う。

use std::fs;
use std::path::Path;

use document::{Block, Content};

use super::read;

/// 文書の順に並べた、かたまりと項目と行の番号。
fn lines(source: &str) -> Vec<(&'static str, usize)> {
    fn walk(blocks: &[Block], found: &mut Vec<(&'static str, usize)>) {
        for block in blocks {
            match &block.content {
                Content::List { items, .. } => {
                    for item in items {
                        found.push(("li", item.line));
                        // 最初の段落は、項目と同じ行にある
                        let is_first = |b: &&Block| b.line == item.line;
                        let skip = item.blocks.iter().take_while(is_first).count();
                        walk(&item.blocks[skip..], found);
                    }
                }
                Content::Table { rows, .. } => found.extend(rows.iter().map(|r| ("tr", r.line))),
                Content::Quote(blocks) => {
                    found.push(("quote", block.line));
                    walk(blocks, found);
                }
                _ => found.push(("block", block.line)),
            }
        }
    }
    let mut found = Vec::new();
    walk(&read(source).blocks, &mut found);
    found
}

#[test]
fn every_block_knows_its_line() {
    let block = |lines: &[usize]| lines.iter().map(|l| ("block", *l)).collect::<Vec<_>>();
    let items = |lines: &[usize]| lines.iter().map(|l| ("li", *l)).collect::<Vec<_>>();
    assert_eq!(lines("# Head\n\npara one\n\npara two\n"), block(&[0, 2, 4]));
    assert_eq!(lines("- alpha\n- beta\n- gamma\n"), items(&[0, 1, 2]));
    assert_eq!(lines("- alpha\n  continued\n- beta\n"), items(&[0, 2]));
    assert_eq!(lines("- alpha\n    - nested\n- beta\n"), items(&[0, 1, 2]));
    assert_eq!(lines("1. one\n   cont\n2. two\n3. three\n"), items(&[0, 2, 3]));
    assert_eq!(lines("- a\n\n- b\n\n- c\n"), items(&[0, 2, 4]));
    assert_eq!(lines("- a\n- b"), items(&[0, 1]));
    assert_eq!(lines("| a | b |\n|:--|--:|\n| 1 | 2 |\n| 3 | 4 |\n"), [("tr", 0), ("tr", 2), ("tr", 3)]);
    assert_eq!(
        lines("```\n| a |\n|:--|\n```\n\n| x |\n|:--|\n| 1 |\n"),
        [("block", 0), ("tr", 5), ("tr", 7)]
    );
    assert_eq!(lines("> - a\n> - b\n\ntail\n"), [("quote", 0), ("li", 0), ("li", 1), ("block", 3)]);
    assert_eq!(lines(""), []);
}

#[test]
fn any_line_ending_counts_the_same() {
    let source = "- a\n- b\n\n| x |\n|:--|\n| 1 |\n\n# H\n\npara\n";
    for ending in ["\r\n", "\r"] {
        assert_eq!(lines(&source.replace('\n', ending)), lines(source), "{ending:?}");
    }
}

/// 自分の文書で、項目と表の行が、本当にその行を指しているか。
#[test]
fn real_documents_point_at_their_lines() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let mut seen = 0;
    for entry in fs::read_dir(docs).expect("docs").flatten() {
        if entry.path().extension().is_none_or(|kind| kind != "md") {
            continue;
        }
        let source = fs::read_to_string(entry.path()).expect("read").replace("\r\n", "\n");
        let rows: Vec<_> = source.split('\n').collect();
        let found = lines(&source);
        for (kind, line) in &found {
            let row = rows[*line].trim_start_matches([' ', '>']);
            let is_there = match *kind {
                "li" => row.starts_with(['-', '*', '+']) || row.starts_with(|c: char| c.is_ascii_digit()),
                "tr" => row.contains('|'),
                _ => true,
            };
            assert!(is_there, "{kind} {line}: {row}");
        }
        assert!(found.is_sorted_by_key(|(_, line)| *line), "{:?}", entry.path());
        seen += found.len();
    }
    assert!(seen > 100, "{seen}");
}
