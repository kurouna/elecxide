//! 元の本文の行。一緒に送るのに使う。

use document::{Block, Content};

use super::read;

fn lines(source: &str) -> Vec<usize> {
    fn walk(blocks: &[Block], found: &mut Vec<usize>) {
        for block in blocks {
            found.push(block.line);
            match &block.content {
                Content::Quote(blocks) => walk(blocks, found),
                Content::List { items, .. } => {
                    for item in items {
                        found.push(item.line);
                        walk(&item.blocks, found);
                    }
                }
                Content::Table { rows, .. } => found.extend(rows.iter().map(|row| row.line)),
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    walk(&read(source).blocks, &mut found);
    found
}

#[test]
fn every_block_knows_its_line() {
    assert_eq!(lines("<h1>a</h1>\n\n<p>\nb\n</p>\nc\n<hr>"), [0, 2, 5, 6]);
    assert_eq!(lines("<div>\n\n  a\n</div>\n<pre>\nx</pre>"), [2, 4]);
    assert_eq!(lines("<ul>\n<li>a\n<li>\nb\n</ul>"), [0, 1, 1, 2, 3]);
    assert_eq!(lines("\n<table>\n<tr>\n<th>a\n<tr><td>b\n</table>\nc"), [1, 2, 4, 6]);
    assert_eq!(lines("<!--\n\n--><script>\n\n</script\n><p\nid=x>a\n<img\nsrc=y>\n<p>b"), [5, 8 + 1]);
    assert_eq!(lines("<blockquote>\n&amp;\n\na</blockquote>"), [0, 1]);
}

/// 書かれていない要素と、見せないものの後ろの要素も、書かれた所の行になる。
#[test]
fn a_line_is_that_of_what_was_read_last() {
    assert_eq!(lines("<!--\n\n\n--><p>a</p>"), [3]);
    assert_eq!(lines("a<!--\n--><hr>"), [0, 1]);
    assert_eq!(lines("<table>\n\n<td>a<td>b</table>"), [0, 2]);
    assert_eq!(lines("<q>a<p>b\n\n</q>"), [0, 0, 2]);
    assert_eq!(lines("<math>\n<![CDATA[\n\na]]></math>"), [3]);
}

#[test]
fn any_line_ending_counts_the_same() {
    let source = "<h1>a</h1>\n\n<p>b\nc</p>\n<pre>\nx\ny</pre>\n<ul>\n<li>d\n</ul>";
    for ending in ["\r\n", "\r"] {
        assert_eq!(read(&source.replace('\n', ending)), read(source), "{ending:?}");
    }
}
