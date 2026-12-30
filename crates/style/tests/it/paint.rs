use style::{Face, Style, Theme, segments};

#[test]
fn colours_overlap_in_order() {
    let theme = Theme::named("slate-dark");
    let (keyword, region) = (theme.style(Face::Keyword), theme.style(Face::Region));
    let s = segments(10, &[(0..4, Face::Keyword), (2..6, Face::Region)], &theme);
    let ranges: Vec<_> = s.iter().map(|(r, _)| r.clone()).collect();
    assert_eq!(ranges, [0..2, 2..4, 4..6, 6..10]);
    // 選択は背景だけを変え、文字の色は残す
    assert_eq!((s[1].1.color, s[1].1.background), (keyword.color, region.background));
    assert_eq!(s[3].1, Style::default());
    assert!(segments(0, &[], &theme).is_empty());
}

#[test]
fn a_strike_stays_on_struck_letters_only() {
    let theme = Theme::named("slate-dark");
    let spans = [(0..6, Face::Heading), (2..4, Face::Strike), (3..6, Face::Link)];
    let struck: Vec<_> = segments(8, &spans, &theme).into_iter().filter(|(_, s)| s.strike).collect();
    assert_eq!(struck.iter().map(|(r, _)| r.clone()).collect::<Vec<_>>(), [2..3, 3..4]);
    assert_eq!(struck[0].1.color, theme.style(Face::Heading).color, "色は、下のもののまま");
    assert!(struck[1].1.underline, "リンクの線も残る");
}
