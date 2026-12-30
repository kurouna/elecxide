//! 表。

use document::{Align, Content};
use style::Face;

use super::{assert_shapes, read};

#[test]
fn cells_are_placed_in_columns() {
    assert_shapes(&[
        (
            "<table>\n<thead>\n<tr><th>a</th><th>b</th></tr>\n</thead>\n<tbody>\n<tr><td>1</td><td>2</td></tr>\n\
             </tbody>\n</table>",
            "table(a|b/1|2)",
        ),
        ("<table><tr><th>a<th>b<tr><td>1<td>2</table>c", "table(a|b/1|2) p(c)"),
        ("<table><thead><th>a<th>b<tbody><td>1<td>2</table>", "table(a|b/1|2)"),
        ("<table><tr><td>a<td>b<tr><td>1</table>", "table(a|b/1|)"),
        ("<table><tr><td colspan=2>a<td>b<tr><td>1<td>2<td>3</table>", "table(a||b/1|2|3)"),
        ("<table><tr><td rowspan=2>a<td>b<tr><td>1<tr><td>2<td>3</table>", "table(a|b/|1/2|3)"),
        ("<table><tr><td rowspan=0>a<td>b<tr><td>1<tr><td>2</table>", "table(a|b/|1/|2)"),
        ("<table><tr><td>a<td>b<td rowspan=2>c<tr><td>1</table>", "table(a|b|c/1||)"),
        ("<table><caption>x</caption><tr><th>a</table>", "p(x) table(a)"),
        ("<table>x<tr>y<th>a</table>", "p(x) p(y) table(a)"),
        ("<table><tr></tr></table><table></table>", ""),
        ("<td>a</td>", "p(a)"),
        ("<ul><li><table><tr><th>a</table><li>b</ul>", "ul(li(table(a)) li(p(b)))"),
    ]);
}

#[test]
fn a_cell_becomes_one_text() {
    assert_shapes(&[
        ("<table><tr><th><p>a</p><p>b</p><th>c<br>d</table>", "table(a\nb|c\nd)"),
        (
            "<table><tr><th>a<ul><li>b<li><input type=checkbox>c</ul><th><ol start=2><li>d</ol></table>",
            "table(a\n• b\n☐ c|2. d)",
        ),
        ("<table><tr><th><img src=a.png alt=a><th>b</table>", "table(a|b)"),
    ]);
}

/// 上から続く欄と重なっても、上の欄は書かれた段まで続く。
#[test]
fn overlapping_cells_keep_the_longer_one() {
    assert_shapes(&[
        ("<table><tr><th>a<th rowspan=3>b<tr><td colspan=2>c<tr><td>d<td>e</table>", "table(a|b|/c||/d||e)"),
        (
            "<table><tr><th>a<th rowspan=2>b<tr><td colspan=2 rowspan=2>c<tr><td>d</table>",
            "table(a|b|/c||/||d)",
        ),
    ]);
}

/// 段を続けられるのは、同じ `thead` か `tbody` の中だけ。
#[test]
fn cells_do_not_go_on_into_the_next_section() {
    assert_shapes(&[
        ("<table><thead><tr><th rowspan=2>a<th>b<tbody><tr><td>1<td>2</table>", "table(a|b/1|2)"),
        (
            "<table><tbody><tr><td rowspan=0>a<td>b<tr><td>1</tbody><tr><td>2<td>3</table>",
            "table(a|b/|1/2|3)",
        ),
    ]);
}

#[test]
fn every_item_in_a_cell_has_its_own_line() {
    assert_shapes(&[
        ("<table><tr><th><ul><li></li><li>b</ul><th>c</table>", "table(•\n• b|c)"),
        ("<table><tr><th><ul><li><ul><li>a</ul><li></ul><th>c</table>", "table(•\n◦ a\n•|c)"),
        ("<table><tr><th><p><input type=checkbox><p>b<th>c</table>", "table(☐\nb|c)"),
        ("<table><tr><th><ul><li>a<p>b</ul>d<th>c</table>", "table(• a\nb\nd|c)"),
    ]);
}

/// ページを並べるための表は、中身だけを見せる。
#[test]
fn a_table_for_layout_is_opened() {
    assert_shapes(&[
        ("<table><tr><td><h1>a</h1><p>b</p><td>c</table>", "h1(a) p(b) p(c)"),
        ("<table><tr><td><table><tr><th>a<th>b</table><td>c</table>", "table(a|b) p(c)"),
        ("<table><tr><td>a<tr><td>b</table>", "p(a) p(b)"),
        ("<table><tr><td><pre>a</pre><td>b</table>", "code:(a) p(b)"),
        ("<table id=x><tr><td>a</table>", "p(a)#x"),
    ]);
}

#[test]
fn columns_have_an_alignment() {
    let found =
        read("<table><tr><th>a<th align=center>b<th>c<tr align=right><td align=left>1<td>2<td>3</table>");
    let Content::Table { columns, .. } = &found.blocks[0].content else { panic!("{found:?}") };
    assert_eq!(columns, &[Align::Left, Align::Center, Align::Right]);
}

#[test]
fn a_heading_at_the_side_stands_out() {
    let found = read("<table><tr><th>a<th>b<tr><th>c<td>d</table>");
    let Content::Table { rows, .. } = &found.blocks[0].content else { panic!("{found:?}") };
    assert_eq!(rows[1].cells[0].spans, [(0..1, Face::Strong)]);
    assert_eq!(rows[1].cells[1].spans, []);
}

/// 数を大きく書いただけの表で、メモリを使い切らない。
#[test]
fn a_huge_table_is_not_laid_out() {
    let wide = format!("<table>{}</table>", "<tr><td colspan=1000>a<td>b".repeat(2000));
    let numbers = format!("<table><tr><td colspan={0} rowspan={0}>a<td>b</table>", usize::MAX);
    let uneven = format!("<table><tr>{}{}</table>", "<td>a".repeat(50_000), "<tr><td>b".repeat(50_000));
    for (source, count) in [(wide, 4000), (numbers, 2), (uneven, 100_000)] {
        assert_eq!(read(&source).blocks.len(), count);
    }
}
