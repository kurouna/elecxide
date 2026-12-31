use paper::{Body, Layout, Usage};

use crate::{A4, whole};

fn pdf(title: &str, layout: &Layout) -> String {
    whole(title, Body::Plain(""), Usage::Pdf(layout))
}

/// `@page { size: … }` の行。
fn rule(title: &str, layout: &Layout) -> String {
    let page = pdf(title, layout);
    page.lines().find(|line| line.starts_with("@page { size")).expect("a rule").to_owned()
}

#[test]
fn the_title_is_the_name() {
    let page = pdf("</title>日本 & \"a\"", &A4);
    assert!(page.contains("<title>&lt;/title&gt;日本 &amp; &quot;a&quot;</title>"), "{page}");
    assert!(page.contains("<meta charset=\"utf-8\">"));
}

/// 紙はいつも白い。
#[test]
fn paper_is_white() {
    let ink = paper::ink();
    assert_eq!((ink.background.0, ink.foreground.0, ink.is_dark), (0xffff_ffff, 0xff, false));
    assert!(pdf("a", &A4).contains("background: #fff;"));
}

#[test]
fn the_sheet_is_given_in_millimetres() {
    assert_eq!(rule("a", &A4), "@page { size: 210mm 297mm; margin: 15mm; }");
    let tabloid = Layout { width: 431.8, height: 279.4, margin: 0., has_header: false };
    assert_eq!(rule("a", &tabloid), "@page { size: 431.8mm 279.4mm; margin: 0mm; }");
}

/// 上と下は、文字の入る分だけ空ける。左右は、言われたとおり。
#[test]
fn a_header_needs_room() {
    let margin = |margin| {
        let rule = rule("a.md", &Layout { margin, has_header: true, ..A4 });
        assert!(rule.contains("@top-right { content: \"a.md\"; }"), "{rule}");
        assert!(rule.contains("counter(page) \" / \" counter(pages)"), "{rule}");
        rule.split_once("margin: ").expect("a margin").1.split(';').next().map(str::to_owned)
    };
    assert_eq!(margin(0.).as_deref(), Some("12mm 0mm"));
    assert_eq!(margin(20.).as_deref(), Some("20mm 20mm"));
}

#[test]
fn a_name_does_not_leave_the_style() {
    let odd = "a\"; } </style><script>\\\n日本\0";
    let rule = rule(odd, &Layout { has_header: true, ..A4 });
    let expected = r#"content: "a\22 ; } \3c /style>\3c script>\5c \a 日本"; }"#;
    assert!(rule.contains(expected), "{rule}");
}

/// 何も読みに行けず、合い言葉を持つもののほかは何も動かない。
#[test]
fn only_our_own_script_runs() {
    let policy = |page: &str| {
        let (_, rest) = page.split_once("Content-Security-Policy\" content=\"").expect("a policy");
        rest.split('"').next().expect("quoted").to_owned()
    };
    let closed = "default-src 'none'; img-src data:; style-src 'unsafe-inline'";
    let page = pdf("a", &A4);
    assert_eq!((policy(&page).as_str(), page.contains("<script")), (closed, false));

    let page = whole("a", Body::Plain("x"), Usage::Print { secret: "s3" });
    assert_eq!(policy(&page), format!("{closed}; script-src 'nonce-s3'"));
    assert!(page.contains("<script nonce=\"s3\">addEventListener(\"load\", () => print())</script>"));
    // 紙は、印刷の画面で選ぶ。ここで決めると、選べなくなる
    assert!(!page.contains("@page { size"), "{page}");
}

/// ブラウザは、書いていない隅に自分の見出しを入れる。左下は、ファイルの場所。
#[test]
fn the_place_of_the_page_is_not_printed() {
    let page = whole("a", Body::Plain("x"), Usage::Print { secret: "s3" });
    assert!(page.contains("@page { @bottom-left { content: \"\"; } }"), "{page}");
}

#[test]
fn a_tab_is_as_wide_as_in_the_editor() {
    assert!(pdf("a", &A4).contains("tab-size: 4;"));
}
