//! 編集の途中や、わざと崩した文書でも、短い時間で、溢れずに読める。

use std::time::Duration;

use stopwatch::time;

use super::read;

/// 大きさに比例していれば、最適化しない組み立てでも届かない。2 乗なら、はるかに超える。
const ENOUGH: Duration = Duration::from_secs(20);

fn is_read_quickly(name: &str, source: String) {
    let (_, took) = time(|| read(&source));
    println!("{name}: {took:?}");
    assert!(took < ENOUGH, "{name}: {took:?}");
}

#[test]
fn hidden_html_takes_time_in_proportion() {
    let many = 40_000;
    is_read_quickly("style", format!("<div>\n{}\n</div>\n", "<style></style>".repeat(many)));
    is_read_quickly("script", format!("<div>\n{}\n</div>\n", "<script>".repeat(many)));
    is_read_quickly("quotes", format!("<div>\n{}\n</div>\n", "<a b=\"".repeat(many)));
    is_read_quickly("comments", format!("<div>\n{}\n</div>\n", "<!--".repeat(many)));
    is_read_quickly("less", format!("<div>\n{}\n</div>\n", "<".repeat(many)));
}

/// 閉じ合うものを、深く入れる。
#[test]
fn deep_marks_take_time_in_proportion() {
    let many = 20_000;
    for (open, close) in
        [("**", "**"), ("*a ", " a*"), ("[", "](a)"), ("![", "](a)"), ("<b>", "</b>"), ("(", ")")]
    {
        is_read_quickly(open, format!("{}x{}", open.repeat(many), close.repeat(many)));
    }
    // 始まりと終わりの名前が違うもの。閉じる相手を探すたびに、全部を見ない
    for (open, close) in [("<b>", "</i>"), ("<i><b>", "</i>")] {
        is_read_quickly(open, format!("{}x{}", open.repeat(4 * many), close.repeat(4 * many)));
    }
    let same: String = (0..many).map(|i| format!("# a-{i}\n# a\n")).collect();
    is_read_quickly("names", same);
}

#[test]
fn decorated_words_take_time_in_proportion() {
    let many = 400_000;
    is_read_quickly("strong", "**a** ".repeat(many));
    is_read_quickly("images", "![a](b) c ".repeat(many / 4));
    is_read_quickly("linked images", "[![a](b)](c) d ".repeat(many / 4));
}

#[test]
fn marks_without_end_take_time_in_proportion() {
    let many = 50_000;
    for mark in [
        "*", "* ", "_", "**a ", "*a_ ", "> ", ">", "- ", "1. ", "[", "![", "[a](", "`", "~", "|", "<", "&",
        "<a ", "\\", "[^a]", "[^a]: ", "# a\n", "- a\n", "a\n\n", "|a", "a|\n-|\n",
    ] {
        is_read_quickly(mark, mark.repeat(many));
    }
}

/// 番号で書いた CR も、見せる本文には入らない。バッファの改行は、いつも LF。
#[test]
fn a_carriage_return_by_number_is_a_line_feed() {
    for source in [
        "a&#13;b",
        "a&#x0D;&#x0A;b",
        "# a&#13;",
        "- a&#13;b",
        "a|b\n-|-\nx&#13;y|1",
        "[a&#13;b](c \"d&#13;\")",
        "![a&#13;b](c)",
        "![](a&#13;b)",
        "<img src=\"a&#13;b\">",
        "<b>a&#13;b</b>",
        "```x&#13;y\nz\n```",
        "a[^1]\n\n[^1]: x&#13;y",
    ] {
        let sheet = document::typeset(&crate::read(source));
        assert!(!sheet.text.contains('\r'), "{source:?}: {:?}", sheet.text);
        assert_eq!(sheet.text.split('\n').count(), sheet.form.looks.len(), "{source:?}");
    }
}
