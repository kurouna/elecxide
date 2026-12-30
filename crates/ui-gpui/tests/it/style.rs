use editor::Face;
use host::{Style, Theme};
use ui_gpui::style::segments;

#[test]
fn colours_overlap_in_order() {
    let (theme, _) = Theme::named("slate-dark");
    let (keyword, region) = (theme.style(Face::Keyword), theme.style(Face::Region));
    let s = segments(10, &[(0..4, Face::Keyword), (2..6, Face::Region)], &theme);
    let ranges: Vec<_> = s.iter().map(|(r, _)| r.clone()).collect();
    assert_eq!(ranges, [0..2, 2..4, 4..6, 6..10]);
    // 選択は背景だけを変え、文字の色は残す
    assert_eq!((s[1].1.color, s[1].1.background), (keyword.color, region.background));
    assert_eq!(s[3].1, Style::default());
    assert!(segments(0, &[], &theme).is_empty());
}
