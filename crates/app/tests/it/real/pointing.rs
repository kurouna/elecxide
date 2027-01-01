use super::{App, GROUND, is_skipped, start, start_in};

/// 1 行だけの本文で、大きく空いた所の後ろの文字が始まる画素。
fn after_the_gap(app: &App) -> Option<(i16, i16)> {
    /// 1 行の文字の高さより小さく、飾りより大きい。
    const TALL: usize = 12;
    /// 字と字の間より広く、タブの空きより狭い。
    const GAP: usize = 16;
    let picture = app.actor.picture().expect("picture");
    let rows: Vec<_> = picture.pixels.chunks(picture.width.max(1)).collect();
    let top = rows.iter().position(|row| row.iter().any(|color| *color != GROUND))?;
    // 描いている途中の絵では、下の端にだけ何かがあることもある
    let line = rows.get(top..top + TALL)?;
    let has_ink = |x: &usize| line.iter().any(|row| row[*x] != GROUND);
    let inked: Vec<usize> = (0..picture.width).filter(has_ink).collect();
    let (_, after) = inked.iter().zip(inked.iter().skip(1)).find(|(a, b)| *b - *a > GAP)?;
    Some((i16::try_from(*after).ok()?, i16::try_from(top + TALL / 2).ok()?))
}

/// 全角とタブのある行でも、押した文字の所にカーソルが行く。ガラスの絵が上に重なっていても、押せる。
/// 元: elecxzy `test/e2e/mouse.test.mjs`
#[test]
fn a_click_lands_on_the_letter_under_it() {
    if is_skipped() {
        return;
    }
    let content = "日本\txyz";
    let mut app = start("click", "", content);
    app.keys("C-e");
    let mut place = None;
    app.until("本文", |app| {
        place = after_the_gap(app);
        place.is_some()
    });
    let (x, y) = place.expect("a place");
    app.actor.click(x, y).expect("click");
    app.type_text("A");
    assert_eq!(app.saved(), "日本\tAxyz");
    app.actor.click(0, y).expect("click");
    app.type_text("B");
    app.actor.click(600, y).expect("click");
    app.type_text("C");
    assert_eq!(app.saved(), "B日本\tAxyzC");

    let mut app = start("click-crt", r#", "crtEffect": true"#, content);
    app.keys("C-e");
    app.actor.click(x, y).expect("click");
    app.type_text("A");
    assert_eq!(app.saved(), "日本\tAxyz");
}

#[test]
fn pressing_a_tab_shows_its_file() {
    if is_skipped() {
        return;
    }
    let mut first = start("tab", r#", "showFileTabs": true"#, "a");
    std::fs::write(first.dir.path().join("b.txt"), "b").expect("file");
    first.keys("C-x C-c");
    let mut app = start_in("tab-again", first.ends(), &["a.txt", "b.txt"]);
    app.until("2 つめ", |app| app.actor.title().starts_with("b.txt - "));
    app.actor.click(30, 10).expect("click");
    app.until("いちばん左", |app| app.actor.title().starts_with("*scratch* - "));
}
