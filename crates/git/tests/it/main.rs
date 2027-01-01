//! 元: elecxzy `electron/main/{gitHead,GitService}.test.ts`

mod safety;

use git::{Change, Commit, Head, LineKind, Status, commits, diff_lines, file_changes, gitdir};
use proptest::prelude::*;

/// 記録が続いても、次のものがずれない。元: elecxzy `src/utils/gitStatus.test.ts`
#[test]
fn unusual_records_do_not_shift_the_rest() {
    let records = [
        "2 C. N... 1 1 1 a b C100 copy.rs",
        "one.rs",
        "2 RD N... 1 1 0 a b R100 gone.rs",
        "two.rs",
        "1 broken",
        "1 .A N... 0 0 1 a b intent.rs",
        "1 .T N... 1 1 1 a b link",
        "1 AD N... 0 1 0 a b lost.rs",
        "2 R. short",
        "three.rs",
        "? z.rs",
    ];
    let status = Status::parse(&records.join("\0"));
    let shown: Vec<_> =
        status.entries.iter().map(|e| (e.path.as_str(), e.change, e.from.as_deref())).collect();
    let wanted = [
        ("copy.rs", Change::Added, None),
        ("gone.rs", Change::Deleted, Some("two.rs")),
        ("intent.rs", Change::Added, None),
        ("link", Change::Modified, None),
        ("lost.rs", Change::Deleted, None),
        ("z.rs", Change::Untracked, None),
    ];
    assert_eq!(shown, wanted);
}

#[test]
fn heads() {
    let head = |s: &str| Head::parse(s).map(|h| h.to_string());
    assert_eq!(head("ref: refs/heads/main\n").as_deref(), Some("main"));
    assert_eq!(head("ref:refs/heads/feat/日本語").as_deref(), Some("feat/日本語"));
    assert_eq!(head(&format!("{}\n", "ABCDEF0123".repeat(4))).as_deref(), Some("HEAD@abcdef0"));
    assert_eq!(head(&"a".repeat(64)).as_deref(), Some("HEAD@aaaaaaa"));
    let long = head(&format!("ref: refs/heads/{}", "あ".repeat(30))).expect("branch");
    assert_eq!((long.chars().count(), long.ends_with('…')), (24, true));
    for bad in ["", "ref: refs/heads/.invalid", "ref: refs/tags/v1", "abc", "ref: refs/heads/", "x\ny"] {
        assert_eq!(head(bad), None, "{bad:?}");
    }
}

#[test]
fn a_worktree_points_elsewhere() {
    assert_eq!(gitdir("gitdir: ../.git/modules/x \n"), Some("../.git/modules/x"));
    assert_eq!((gitdir("gitdir:\n"), gitdir("nothing")), (None, None));
}

#[test]
fn status_lists_what_changed() {
    let output = [
        "# branch.oid 1234",
        "# branch.head main",
        "# branch.upstream origin/main",
        "# branch.ab +2 -1",
        "1 .M N... 100644 100644 100644 aaa bbb src/with space.rs",
        "1 A. N... 000000 100644 100644 000 bbb new.rs",
        "1 AD N... 000000 100644 000000 000 bbb gone.rs",
        "2 R. N... 100644 100644 100644 aaa bbb R100 to.rs",
        "from.rs",
        "u UU N... 100644 100644 100644 100644 a b c both.rs",
        "? 日本語.txt",
    ];
    let status = Status::parse(&output.map(|l| format!("{l}\0")).concat());
    assert_eq!((status.branch.as_deref(), status.upstream.as_deref()), (Some("main"), Some("origin/main")));
    assert_eq!((status.ahead, status.behind), (2, 1));
    let shown: Vec<_> = status.entries.iter().map(|e| (e.change.letter(), e.path.as_str())).collect();
    let expected = [
        ("!", "both.rs"),
        ("D", "gone.rs"),
        ("A", "new.rs"),
        ("M", "src/with space.rs"),
        ("R", "to.rs"),
        ("U", "日本語.txt"),
    ];
    assert_eq!(shown, expected);
    assert_eq!(Status::parse("# branch.head (detached)\0").branch, None);
}

#[test]
fn history() {
    let output = "aa\u{1f}a\u{1f}Me\u{1f}2 days ago\u{1f}HEAD -> main, tag: v1\u{1f}fix: x\u{1e}\nbb\u{1f}b\u{1f}You\u{1f}1 year ago\u{1f}\u{1f}\u{1e}\n";
    let all = commits(output);
    assert_eq!((all.len(), all[0].refs.len(), all[0].subject.as_str()), (2, 2, "fix: x"));
    assert_eq!((all[1].id.as_str(), all[1].refs.len(), all[1].subject.as_str()), ("bb", 0, ""));
    assert!(all.iter().all(|c| !c.is_unsent));
    // 先に、まだ送っていないものの番号だけが並ぶ
    let all = commits(&["bb\u{1e}\ncc\u{1e}\n", output].concat());
    assert_eq!(
        all.iter().map(|c| (c.id.as_str(), c.is_unsent)).collect::<Vec<_>>(),
        [("aa", false), ("bb", true)]
    );
    let files = file_changes("M\0a.rs\0R090\0old.rs\0new.rs\0A\0b.rs\0");
    let shown: Vec<_> = files.iter().map(|f| (f.change, f.path.as_str())).collect();
    assert_eq!(shown, [(Change::Modified, "a.rs"), (Change::Renamed, "new.rs"), (Change::Added, "b.rs")]);
    assert_eq!(files.iter().map(|f| f.from.as_deref()).collect::<Vec<_>>(), [None, Some("old.rs"), None]);
}

#[test]
fn ages_are_short() {
    let short = |age: &str| Commit { age: age.into(), ..Commit::default() }.short_age();
    assert_eq!(
        ["3 days ago", "1 year, 2 months ago", "5 months ago", "2 minutes ago"].map(short),
        ["3d", "1y", "5mo", "2m"]
    );
    assert_eq!(short("in the future"), "");
}

#[test]
fn a_diff_knows_the_lines_of_the_new_text() {
    let output = "diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n@@ -3,3 +4,3 @@ fn f()\n a\n--- b\n+++ c\n d\n@@ -20 +21,0 @@\n-e\n\\ No newline at end of file\n";
    let lines: Vec<_> = diff_lines(output).map(|l| (l.kind, l.text, l.line)).collect();
    use LineKind::{Added, Context, Note, Place, Removed};
    let expected = [
        (Place, "@@ -3,3 +4,3 @@ fn f()", Some(3)),
        (Context, " a", Some(3)),
        (Removed, "--- b", Some(4)),
        (Added, "+++ c", Some(4)),
        (Context, " d", Some(5)),
        (Place, "@@ -20 +21,0 @@", Some(20)),
        (Removed, "-e", Some(20)),
        (Note, "\\ No newline at end of file", None),
    ];
    assert_eq!(lines, expected);
    let binary: Vec<_> =
        diff_lines("diff --git a/x b/x\nBinary files a/x and b/x differ\n").map(|l| l.kind).collect();
    assert_eq!(binary, [Note]);
}

proptest! {
    #[test]
    fn nothing_panics(s in "[#12u?MRA .+\\-\u{0}\u{1e}\u{1f}a-z0-9\n]{0,80}") {
        let _ = (Head::parse(&s), gitdir(&s), Status::parse(&s), commits(&s), file_changes(&s), diff_lines(&s).count());
    }
}
