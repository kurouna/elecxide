use proptest::prelude::*;
use ui_gpui::layout::glyphs::Glyphs;

#[test]
fn tabs_reach_the_next_stop() {
    assert_eq!(Glyphs::new("a\tb", 4).text, "a   b");
    assert_eq!(Glyphs::new("あ\tb", 4).text, "あ  b");
    assert_eq!(Glyphs::new("\t\t", 2).text, "    ");
}

#[test]
fn control_characters_are_visible() {
    assert_eq!(Glyphs::new("a\u{1}\u{1B}", 4).text, "a␁␛");
}

#[test]
fn a_position_inside_a_tab_is_its_start() {
    let g = Glyphs::new("a\tb", 4);
    let source: Vec<_> = (0..=5).map(|i| g.to_source(i)).collect();
    assert_eq!(source, [0, 1, 1, 1, 2, 3]);
}

proptest! {
    #[test]
    fn positions_survive_the_round_trip(line in "[a-c\t\u{1}\u{7}あ😀]{0,20}", tab in 1..9usize) {
        let g = Glyphs::new(&line, tab);
        for (at, _) in line.char_indices().chain([(line.len(), ' ')]) {
            let shown = g.to_shown(at);
            prop_assert!(g.text.is_char_boundary(shown));
            prop_assert_eq!(g.to_source(shown), at);
        }
    }
}
