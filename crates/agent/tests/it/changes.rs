use agent::{Change, Event, Talk, ToolChange, ToolContent, ToolState};
use proptest::prelude::*;

use crate::{root, sheet, tool};

/// 書き換えの見せ方だけを、行ごとに。
fn shown(old: &str, new: &str) -> Vec<String> {
    let mut talk = Talk::default();
    let content = Some(vec![ToolContent::Change(Change::new(root().join("a.rs"), Some(old), new))]);
    talk.take(Event::Tool(ToolChange { content, ..tool("t", ToolState::Done) }));
    talk.fold(0);
    let text = sheet(&talk).text;
    let (_, change) = text.split_once("a.rs\n\n").expect("the name of the file");
    let (change, _) = change.split_once("\n\nStarting…").expect("the state");
    change.lines().map(str::to_owned).collect()
}

/// 前後に見せる行が重なるほど近くても、1 度ずつ、順に見せる。
#[test]
fn changes_close_to_each_other_are_joined() {
    assert_eq!(shown("a\nb\nc\nd", "A\nb\nC\nd"), ["- a", "+ A", "  b", "- c", "+ C", "  d"]);
    assert_eq!(
        shown("a\nb\nc\nd\ne", "A\nb\nc\nd\nE"),
        ["- a", "+ A", "  b", "  c", "  d", "- e", "+ E"],
        "間がすべて見えていれば、省いた印は出さない"
    );
    assert_eq!(shown("a\nb\nc", "b"), ["- a", "  b", "- c"]);
}

/// 行の、元の本文での姿と新しい本文での姿。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Kept,
    Removed,
    Added,
}

proptest! {
    /// 変わった行はすべて、変わらない行は変わった所から 2 行までを、1 度ずつ見せる。間を省いた所にだけ印がある。
    #[test]
    fn every_change_is_shown_with_its_neighbours(
        fates in prop::collection::vec(prop::sample::select(vec![Fate::Kept, Fate::Kept, Fate::Kept, Fate::Removed, Fate::Added]), 1..60)
    ) {
        prop_assume!(fates.iter().any(|fate| *fate != Fate::Kept));
        let all: Vec<_> = fates.iter().enumerate().map(|(i, fate)| (*fate, format!("line {i}"))).collect();
        let side = |without| all.iter().filter(|(fate, _)| *fate != without).map(|(_, line)| &**line).collect::<Vec<_>>().join("\n");
        let shown = shown(&side(Fate::Added), &side(Fate::Removed));

        // 変わらない行だけを数えた、変わった所までの近さ
        let near = |at: usize| {
            let kept = |range: &[(Fate, String)]| range.iter().filter(|(fate, _)| *fate == Fate::Kept).count();
            all.iter().enumerate().any(|(i, (fate, _))| {
                *fate != Fate::Kept && kept(&all[at.min(i)..at.max(i)]) <= if i > at { 2 } else { 1 }
            })
        };
        let of = |mark: &str| shown.iter().filter_map(|line| line.strip_prefix(mark)).map(str::to_owned).collect::<Vec<_>>();
        let wanted = |wanted| all.iter().filter(|(fate, _)| *fate == wanted).map(|(_, line)| line.clone()).collect::<Vec<_>>();
        prop_assert_eq!(of("- "), wanted(Fate::Removed));
        prop_assert_eq!(of("+ "), wanted(Fate::Added));
        let context: Vec<_> = all.iter().enumerate().filter(|(i, (fate, _))| *fate == Fate::Kept && near(*i)).collect();
        prop_assert_eq!(of("  "), context.iter().map(|(_, (_, line))| line.clone()).collect::<Vec<_>>());
        let far = |pair: &[(usize, &(Fate, String))]| all[pair[0].0 + 1..pair[1].0].iter().any(|(fate, _)| *fate == Fate::Kept);
        prop_assert_eq!(of("⋯").len(), context.windows(2).filter(|pair| far(pair)).count());
    }
}
