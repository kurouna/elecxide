//! 見せないもの。

use super::assert_shapes;

#[test]
fn what_is_not_for_reading_is_hidden() {
    assert_shapes(&[
        ("<script>if (a < b) alert('<p>x</p>')</script>a", "p(a)"),
        ("a<!-- <p>x</p> -->b", "p(ab)"),
        ("a<!-->b<!--->c<!-- x --!>d", "p(abcd)"),
        ("<!DOCTYPE html><?xml version=1?></ x>a</>", "p(a)"),
        ("<template><p>x<template>y</template>z</template>a", "p(a)"),
        ("<noscript><p>x</p></noscript>a", "p(a)"),
        ("<div hidden>x<div>y</div>z</div>a", "p(a)"),
        ("<p hidden>x<p>a", "p(a)"),
        ("<ul><li hidden>x<li>a</ul>", "ul(li(p(a)))"),
        ("<table><tr hidden><td>x<tr><td>a<td>b</table>", "table(a|b)"),
        ("<img hidden src=a.png><hr hidden>a", "p(a)"),
        ("a<b hidden>x</b>b", "p(ab)"),
        ("<div hidden><h1 id=x>x</h1></div><p>a", "p(a)"),
        ("<head><title>x</title><style>y</style></head><body>a", "p(a)"),
        ("<dialog>x</dialog><dialog open>a</dialog>", "p(a)"),
        ("<iframe src=x>y</iframe><datalist><option>x</datalist>a", "p(a)"),
    ]);
}

/// 元: 「`<style>` の閉じ方の揺れでも CSS の規制が効く」。
#[test]
fn a_style_ends_in_many_ways() {
    assert_shapes(&[
        ("<style>h1 { }</style >a", "p(a)"),
        ("<style>h1 { }</STYLE\n>a", "p(a)"),
        ("<style>h1 { }</style foo>a", "p(a)"),
        ("<style>h1 { }</styles>a", ""),
        ("<style>h1 { }<h1>a</h1>", ""),
    ]);
}

/// `/>` は、HTML では何も閉じない。ブラウザも、`</script>` が来るまでを隠す。
#[test]
fn a_slash_does_not_close_an_element() {
    assert_shapes(&[
        ("a<script/>b", "p(a)"),
        ("a<script/>b</script>c", "p(ac)"),
        ("<div/>a<br/>b", "p(a\nb)"),
        ("<svg><style/><title/><path/></svg>a", "p(a)"),
    ]);
}

#[test]
fn a_drawing_ends_where_the_words_begin() {
    assert_shapes(&[
        ("a <svg viewBox='0 0 1 1'><title>x</title><text>y</text></svg> b", "p(a b)"),
        ("<svg/>a", "p(a)"),
        ("<svg><g><p>a</p>", "p(a)"),
        ("<svg><foreignObject><div>x</div></foreignObject><text>y</text></svg>a", "p(a)"),
        ("<math><mi>x</mi><mo>=</mo><mn>1</mn></math>", "p(x=1)"),
    ]);
}
