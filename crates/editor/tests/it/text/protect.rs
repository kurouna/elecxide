//! 書き換えられない範囲。対話シェルの出力のように、同じバッファの中で打てる所と打てない所を分ける。

use editor::{Buffer, BufferId, Doc, EditKind, Edits, HostEvent, Input, Point, Request, View};
use testkit::Harness;
use text::LineEnding;

/// `$ ` が出力で、その後ろに打つ。
fn shell(body: impl FnOnce(&mut Doc<'_>)) -> String {
    let mut buffer = Buffer::new("*shell*", "$ ".into(), "utf-8".into(), LineEnding::Lf);
    buffer.protect(0..2);
    let mut view = View::new(BufferId(1), &buffer);
    let mut doc = Doc { buffer: &mut buffer, view: &mut view };
    doc.set_cursor(2);
    doc.insert(2, "ls");
    body(&mut doc);
    buffer.text().to_string()
}

#[test]
fn typing_is_accepted_only_after_the_output() {
    let refused = shell(|doc| {
        assert!(!doc.buffer.take_refusal());
        doc.insert(0, "x");
        assert!(doc.buffer.take_refusal(), "出力の頭");
        doc.insert(1, "x");
        doc.delete(1..3);
        assert!(doc.buffer.take_refusal());
        assert!(!doc.buffer.take_refusal(), "知らせるのは 1 度だけ");
    });
    assert_eq!(refused, "$ ls");
    assert_eq!(shell(|doc| doc.delete(2..4)), "$ ");
}

#[test]
fn an_edit_in_several_places_is_refused_as_a_whole() {
    let edits = [(1..2, "x"), (4..4, "x")];
    assert_eq!(shell(|doc| doc.edit(&edits, EditKind::Paste, Point::Before)), "$ ls");
}

#[test]
fn the_owner_can_write_and_undo_stays_after_its_text() {
    let after = shell(|doc| {
        doc.buffer.write_as_owner(&[(2..2, "a\n$ ")]);
        assert!(!doc.undo(), "前の位置の記録では、もう戻せない");
        doc.insert(8, "!");
        assert!(doc.undo());
    });
    assert_eq!(after, "$ a\n$ ls");
}

#[test]
fn commands_and_outside_edits_say_why_nothing_changed() {
    let mut h = Harness::new("ab|cd");
    let id = h.editor.view().buffer;
    h.editor.protect(id, 0..4);
    h.type_text("x");
    assert_eq!((h.message(), h.state()), ("Text is read-only", "ab|cd".into()));
    let seq = h.editor.buffer().log().seq();
    let _ = h.send(Input::Host(HostEvent::Edits(Edits {
        request: Request(0),
        buffer: id,
        seq,
        edits: vec![(1..2, "x".into())],
    })));
    assert_eq!((h.message(), h.text()), ("Text is read-only", "abcd".into()));
    h.keys("C-e").type_text("!");
    assert_eq!(h.state(), "abcd!|");
}

/// 消えていない文字は、キルリングにも入らない。元: elecxzy の `executeZap`
#[test]
fn what_was_not_removed_is_not_killed() {
    for keys in ["C-k", "C-SPC C-f C-w", "M-d", "C-SPC C-f C-f C-x r k"] {
        for is_whole in [true, false] {
            let mut h = Harness::new("kept|\nab cd");
            h.keys("C-a C-k C-n");
            let id = h.editor.view().buffer;
            if is_whole {
                h.keys("C-x C-q");
            } else {
                h.editor.protect(id, 0..h.text().len());
            }
            let before = h.text();
            h.keys(keys);
            let why = if is_whole { "Buffer is read-only" } else { "Text is read-only" };
            assert_eq!((h.message(), h.text()), (why, before), "{keys}");
            h.keys("C-g");
            h.open("other.txt", "|");
            h.keys("C-y");
            assert_eq!(h.text(), "kept", "{keys}");
        }
    }
}
