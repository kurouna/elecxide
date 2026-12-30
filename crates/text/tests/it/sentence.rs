//! elecxzy: Buffer.test.ts「findSentenceBoundary」、src/utils/sentenceSplit.test.ts

use constants::text::SCAN_WINDOW_BYTES;
use text::{Text, sentence_ranges};

#[test]
fn forward_stops_after_terminators_and_at_newlines() {
    let t = Text::from("One. Two? Three! End");
    assert_eq!([0, 4, 9, 16, 20].map(|at| t.next_sentence_end(at)), [4, 9, 16, 20, 20]);
    let nl = Text::from("line one\nline two\nthree");
    assert_eq!([0, 8].map(|at| nl.next_sentence_end(at)), [8, 17]);
}

#[test]
fn backward_skips_spaces_and_starts_after_newlines() {
    let t = Text::from("One. Two? Three! End");
    assert_eq!([20, 16, 10, 5, 0].map(|at| t.prev_sentence_start(at)), [17, 10, 5, 0, 0]);
    let nl = Text::from("line one\nline two\nthree");
    assert_eq!(nl.prev_sentence_start(nl.len()), 18);
    assert_eq!(Text::from("One. Two. Three.").prev_sentence_start(16), 10);
}

#[test]
fn closing_brackets_belong_to_the_sentence() {
    assert_eq!(Text::from("He said \"ok.\" Then left.").next_sentence_end(0), 13);
    let ja = "「はい。」そして帰った。";
    assert_eq!(&ja[..Text::from(ja).next_sentence_end(0)], "「はい。」");
}

#[test]
fn no_terminator() {
    assert_eq!(Text::from("no terminator here").next_sentence_end(0), 18);
    assert_eq!(Text::default().next_sentence_end(0), 0);
    assert_eq!(Text::default().prev_sentence_start(0), 0);
}

#[test]
fn works_across_the_scan_window() {
    let long = "a".repeat(SCAN_WINDOW_BYTES * 2);
    let t = Text::from(format!("Hi. {long}. Bye."));
    assert_eq!(t.next_sentence_end(4), 4 + long.len() + 1);
    assert_eq!(t.prev_sentence_start(4 + long.len()), 4);
    // 窓の端がちょうど終止符と空白の間に来ても、文末を見落とさない
    let edge = Text::from(format!("{}. b", "a".repeat(SCAN_WINDOW_BYTES - 1)));
    assert_eq!(edge.next_sentence_end(0), SCAN_WINDOW_BYTES);
}

#[test]
fn splits_into_trimmed_sentences() {
    let s = "One. Two!  \n\n 三つ。四つ";
    let parts: Vec<&str> = sentence_ranges(s).into_iter().map(|r| &s[r]).collect();
    assert_eq!(parts, ["One.", "Two!", "三つ。", "四つ"]);
}
