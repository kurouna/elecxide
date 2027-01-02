//! 別のアプリを使っている人への知らせ方。

use ui_gpui::layout::attention::{Attention, attention};

#[test]
fn nothing_is_told_about_what_is_already_in_front() {
    for (is_front, has_tray, flashes, tells) in [
        (true, true, false, false),
        (true, false, false, false),
        (false, true, true, true),
        (false, false, true, false),
    ] {
        assert_eq!(attention(is_front, has_tray), Attention { flashes, tells }, "{is_front} {has_tray}");
    }
}
