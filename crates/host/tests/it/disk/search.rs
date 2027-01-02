//! 元: elecxzy `electron/main/grep/{grepCore,grepScan}.test.ts`、`electron/main/ProjectFilesService.test.ts`

use std::fs;
use std::path::Path;

use constants::search::{MAX_FILE_BYTES, MAX_MATCHES};
use editor::{FileMatches, GrepQuery, SearchEnd, SearchSummary};
use host::process::control::Control;
use host::repository::root;
use host::search::{grep, list_files};
use proptest::prelude::*;
use tempfile::TempDir;

fn tree(files: &[(&str, &[u8])]) -> TempDir {
    let dir = tempfile::tempdir().expect("dir");
    for (name, content) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, content).expect("write");
    }
    dir
}

fn query(dir: &Path, pattern: &str) -> GrepQuery {
    let dir = dir.to_owned();
    GrepQuery { pattern: pattern.into(), literal: false, case_sensitive: false, files: String::new(), dir }
}

fn run(query: &GrepQuery) -> (Vec<FileMatches>, SearchSummary) {
    let mut all = Vec::new();
    let summary = grep(query, &Control::default(), |found| all.extend(found));
    (all, summary)
}

/// `名前:行:本文` の並び。
fn rows(files: &[FileMatches]) -> Vec<String> {
    let rows = files.iter().flat_map(|f| f.lines.iter().map(move |l| (f, l)));
    rows.map(|(f, l)| format!("{}:{}:{}", f.name.replace('\\', "/"), l.line + 1, l.text)).collect()
}

fn listed(dir: &Path) -> Vec<String> {
    let mut all = Vec::new();
    assert!(!list_files(dir, &Control::default(), |found| all.extend(found)));
    all
}

#[test]
fn matches_come_in_file_order() {
    let dir =
        tree(&[("b/x.rs", b"no\nlet foo;\r\nfoo foo"), ("a.txt", b"foo"), ("c.md", b"Foo bar"), ("d", b"")]);
    let (files, summary) = run(&query(dir.path(), "foo"));
    assert_eq!(rows(&files), ["a.txt:1:foo", "b/x.rs:2:let foo;", "b/x.rs:3:foo foo", "c.md:1:Foo bar"]);
    assert_eq!((summary.matches, summary.files, &summary.end), (5, 3, &SearchEnd::Finished));
    assert_eq!(files[1].lines[1].found, [0..3, 4..7]);
}

#[test]
fn letters_and_regexps() {
    let dir = tree(&[("a.txt", "a.c\nabc\nΑ日本\n".as_bytes())]);
    let find = |pattern: &str, literal: bool| {
        rows(&run(&GrepQuery { literal, ..query(dir.path(), pattern) }).0).join(",")
    };
    assert_eq!(find("a.c", false), "a.txt:1:a.c,a.txt:2:abc");
    assert_eq!(find("a.c", true), "a.txt:1:a.c");
    assert_eq!(find("^a|本$", false), "a.txt:1:a.c,a.txt:2:abc,a.txt:3:Α日本");
    assert_eq!(find("A", false), "", "大文字を打てば区別する");
    let (_, summary) = run(&query(dir.path(), "("));
    assert!(matches!(summary.end, SearchEnd::Failed(_)));
}

#[test]
fn an_empty_match_counts_once_a_line() {
    let dir = tree(&[("a.txt", b"xyz\n\n")]);
    let (files, summary) = run(&query(dir.path(), "a*"));
    assert_eq!((summary.matches, files[0].lines[0].found.as_slice()), (3, std::slice::from_ref(&(0..0))));
}

#[test]
fn file_names_are_filtered() {
    let dir = tree(&[("a.ts", b"x"), ("b.TS", b"x"), ("c.md", b"x"), ("Makefile", b"x"), ("d.tsx", b"x")]);
    let names = |files: &str| {
        let query = GrepQuery { files: files.into(), ..query(dir.path(), "x") };
        run(&query).0.into_iter().map(|f| f.name).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(names("*.ts"), "a.ts b.TS");
    assert_eq!(names("*.ts;*.md"), "a.ts b.TS c.md");
    assert_eq!(names("?.ts*  Make*"), "Makefile a.ts b.TS d.tsx");
    assert_eq!(names("*.*"), "Makefile a.ts b.TS c.md d.tsx");
    let (_, summary) = run(&GrepQuery { files: "src/*.ts".into(), ..query(dir.path(), "x") });
    assert_eq!(summary.end, SearchEnd::Failed("File patterns match names only, not paths: src/*.ts".into()));
}

#[test]
fn encodings_are_read_and_binaries_are_skipped() {
    let utf16: Vec<u8> =
        [0xFF, 0xFE].into_iter().chain("日本 x".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let dir = tree(&[
        ("bin", b"x\0\0x"),
        ("sjis.txt", b"\x93\xFA\x96\x7B x \x82\xA0\x82\xA2\x82\xA4"),
        ("u16.txt", &utf16),
    ]);
    let (files, summary) = run(&query(dir.path(), "本 x"));
    let encodings: Vec<_> = files.iter().map(|f| f.encoding.as_str()).collect();
    assert_eq!((encodings, summary.binary), (vec!["shift_jis", "utf-16le-with-signature"], 1));
}

#[test]
fn ignored_files_are_left_out() {
    let dir = tree(&[
        (".git/config", b"x"),
        (".gitignore", b"/target\n*.log\n"),
        ("src/a.rs", b"x"),
        ("src/a.log", b"x"),
        ("target/b.rs", b"x"),
        ("node_modules/c.js", b"x"),
    ]);
    assert_eq!(listed(dir.path()), [".gitignore", "src/a.rs"]);
    assert_eq!(rows(&run(&query(dir.path(), "x")).0), ["src/a.rs:1:x"]);
    assert_eq!(root(&dir.path().join("src")), dir.path());
}

/// 近くに書いたものほど強い。`!` は、上で除いたものを戻す。
#[test]
fn nearer_rules_win() {
    let dir = tree(&[
        (".git/info/exclude", b"*.tmp\n"),
        (".gitignore", b"\xEF\xBB\xBF*.log\nlogs/\n!keep.tmp\n"),
        ("a/.gitignore", b"!b.log\n/top.txt\n"),
        ("a/b.log", b"x"),
        ("a/c.log", b"x"),
        ("a/top.txt", b"x"),
        ("a/d/top.txt", b"x"),
        ("a/logs/x.txt", b"x"),
        ("a/.ignore", b"!c.log\n"),
        ("keep.tmp", b"x"),
        ("lost.tmp", b"x"),
    ]);
    let all = [".gitignore", "a/.gitignore", "a/.ignore", "a/b.log", "a/c.log", "a/d/top.txt", "keep.tmp"];
    assert_eq!(listed(dir.path()), all);
    // 途中のフォルダから始めても同じ
    assert_eq!(listed(&dir.path().join("a").join("d")), ["top.txt"]);
    let inner = [".gitignore", ".ignore", "b.log", "c.log", "d/top.txt"];
    assert_eq!(listed(&dir.path().join("a")), inner);
}

/// 作業ツリーでなければ、`.gitignore` は使わない。
#[test]
fn git_rules_need_a_repository() {
    let dir = tree(&[(".gitignore", b"a\n"), (".ignore", b"b\n"), ("a", b""), ("b", b"")]);
    if root(dir.path()) == dir.path() {
        assert_eq!(listed(dir.path()), [".gitignore", ".ignore", "a"]);
    }
}

/// リンクの先は、触るだけで相手に名乗ることがある。
#[test]
fn rules_behind_a_link_are_not_read() {
    for name in [".gitignore", ".ignore"] {
        let dir = tree(&[(".git/config", b""), ("a.txt", b"")]);
        let far = tree(&[("rules", b"a.txt\n")]);
        if !crate::link_file(&dir.path().join(name), &far.path().join("rules")) {
            return;
        }
        assert_eq!(listed(dir.path()), ["a.txt"], "{name}");
    }
}

#[test]
fn without_a_repository_the_folder_is_the_root() {
    let dir = tree(&[("a/b.txt", b"")]);
    let inner = dir.path().join("a");
    // 一時フォルダの上に作業ツリーがあれば、そちらになる
    assert!(inner.starts_with(root(&inner)));
}

#[test]
fn too_many_matches_stop_the_search() {
    let many = "x\n".repeat(MAX_MATCHES + 5);
    let dir = tree(&[("a", many.as_bytes()), ("b", b"x")]);
    let (files, summary) = run(&query(dir.path(), "x"));
    assert_eq!((summary.matches, summary.end), (MAX_MATCHES, SearchEnd::Limit));
    assert_eq!((files.len(), files[0].lines.len()), (1, MAX_MATCHES));
}

/// 見なかったものは、黙っていない。
#[test]
fn what_was_passed_over_is_counted() {
    let dir = tree(&[("a", b"x"), ("b", b"x\0\0\x01y"), ("big", b"x"), ("sub/c", b"x"), ("held", b"x")]);
    let big = fs::File::options().write(true).open(dir.path().join("big")).expect("open");
    big.set_len(MAX_FILE_BYTES + 1).expect("length");
    let has_link = crate::link_file(&dir.path().join("link"), &dir.path().join("a"));
    // ほかのプログラムが、ひとり占めしている
    #[cfg(windows)]
    let _held = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::File::options().read(true).share_mode(0).open(dir.path().join("held")).expect("open")
    };
    #[cfg(not(windows))]
    fs::remove_file(dir.path().join("held")).expect("remove");
    let (files, summary) = run(&query(dir.path(), "x"));
    assert_eq!(rows(&files), ["a:1:x", "sub/c:1:x"]);
    assert_eq!((summary.binary, summary.too_large, summary.links), (1, 1, usize::from(has_link)));
    assert_eq!(summary.unreadable, usize::from(cfg!(windows)));
}

/// 1 行だけで上限を超えても、その行を見せて終わる。長い行は、切って見せる。
#[test]
fn a_line_with_too_many_matches_stops_the_search() {
    let dir = tree(&[("a", "xy".repeat(MAX_MATCHES + 5).as_bytes()), ("b", b"x")]);
    let (files, summary) = run(&query(dir.path(), "x"));
    assert_eq!((files.len(), files[0].lines.len(), summary.end), (1, 1, SearchEnd::Limit));
    assert!(files[0].lines[0].is_cut);
}

#[test]
fn a_stopped_search_ends() {
    let dir = tree(&[("a", b"x")]);
    let mut count = 0;
    let summary = grep(&query(dir.path(), "x"), &crate::stopped(), |_| count += 1);
    assert_eq!((summary.end, count), (SearchEnd::Killed, 0));
}

#[test]
fn a_missing_folder_is_an_error() {
    let (_, summary) = run(&query(Path::new("no/such/dir"), "x"));
    assert!(matches!(summary.end, SearchEnd::Failed(reason) if reason.contains("is not a directory")));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 並行に調べても、1 行ずつ数えたものと同じになる。
    #[test]
    fn nothing_is_lost(contents in prop::collection::vec("[ab\n]{0,40}", 0..30)) {
        let names: Vec<_> = (0..contents.len()).map(|i| format!("{i:03}")).collect();
        let files: Vec<_> = names.iter().zip(&contents).map(|(n, c)| (n.as_str(), c.as_bytes())).collect();
        let dir = tree(&files);
        let mut expected = Vec::new();
        for (name, content) in names.iter().zip(&contents) {
            let lines = content.split('\n').enumerate().filter(|(_, l)| l.contains("ab"));
            expected.extend(lines.map(|(i, l)| format!("{name}:{}:{l}", i + 1)));
        }
        prop_assert_eq!(rows(&run(&query(dir.path(), "ab")).0), expected);
    }
}

/// 除くものは、この計算機の中の、この保管庫のものだけを読む。
#[test]
fn what_the_store_excludes_is_read_only_nearby() {
    let away = tempfile::tempdir().expect("dir");
    fs::create_dir(away.path().join("info")).expect("mkdir");
    fs::write(away.path().join("info").join("exclude"), "/b.txt\n").expect("write");
    fs::write(away.path().join("commondir"), ".\n").expect("write");
    let listed = |store: &std::path::Path| {
        let dir = tempfile::tempdir().expect("dir");
        for name in ["a.txt", "b.txt", "sub/b.txt"] {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            fs::write(path, "").expect("write");
        }
        fs::write(dir.path().join(".git"), format!("gitdir: {}\n", store.display())).expect("write");
        let mut all = Vec::new();
        list_files(dir.path(), &Control::default(), |names| all.extend(names));
        all.retain(|name| name != ".git");
        all
    };
    let near = crate::repository::without_links(away.path());
    assert_eq!(listed(&near), ["a.txt", "sub/b.txt"]);
    let share = crate::repository::like_a_share(&near);
    assert!(share.join("commondir").exists(), "触れば読める");
    assert_eq!(listed(&share), ["a.txt", "b.txt", "sub/b.txt"]);
    // 途中がリンクでも、その先は見に行かない
    let store = tempfile::tempdir().expect("dir");
    crate::repository::link_folder(&store.path().join("info"), &away.path().join("info"));
    assert!(store.path().join("info/exclude").exists(), "触れば読める");
    assert_eq!(listed(store.path()), ["a.txt", "b.txt", "sub/b.txt"]);
}

/// 保存に選べるものは、どれで書いたファイルも探せる。初めの部分だけを見て、バイナリと決めつけない。
#[test]
fn every_encoding_offered_is_searched() {
    for name in constants::files::ENCODINGS {
        let text = if *name == "windows-1252" { "café foo\n" } else { "これは日本語の foo です\n" };
        for times in [1, 2000] {
            let text = text.repeat(times);
            let bytes = host::codec::encode(std::iter::once(&*text), name).expect("text");
            let dir = tree(&[("a.txt", &bytes)]);
            let (found, summary) = run(&query(dir.path(), "foo"));
            let encodings: Vec<_> = found.iter().map(|f| f.encoding.as_str()).collect();
            assert_eq!((encodings, rows(&found).len(), summary.binary), (vec![*name], times, 0));
        }
    }
}

/// 初めの部分だけを先に読んで見分ける。その境目で、読み落とさず、二度数えない。
/// 元: elecxzy `electron/main/grep/grepScan.test.ts`
#[test]
fn the_edge_of_the_first_part_is_read_once() {
    let head = constants::search::BINARY_HEAD_BYTES as usize;
    let filled = |size: usize| [vec![b'x'; size - 3], b"foo".to_vec()].concat();
    let mut across = vec![b'x'; head + 50];
    across[head - 1..head + 2].copy_from_slice(b"foo");
    let wide: Vec<u8> = "foo bar baz\n".repeat(800).encode_utf16().flat_map(u16::to_le_bytes).collect();
    let late = [vec![b'x'; head], b"\nfoo\0\0".to_vec()].concat();
    let files: [(&str, Vec<u8>, usize); 6] = [
        ("exact", filled(head), 1),
        ("more", filled(head + 1), 1),
        ("less", filled(head - 1), 1),
        ("across", across, 1),
        ("utf16", wide, 800),
        ("late", late, 1),
    ];
    for (name, bytes, wanted) in files {
        let dir = tree(&[(name, &bytes)]);
        let (found, summary) = run(&query(dir.path(), "foo"));
        assert_eq!((rows(&found).len(), summary.binary), (wanted, 0), "{name}");
    }
}

/// 文字として読めてしまう短いバイナリも、一致を出さない。2 つのコードを持つ文字のある文書は読む。
#[test]
fn short_binaries_are_skipped_but_doubled_codes_are_not() {
    let doubled = [&b"\x93\xFA\x96\x7B\x8C\xEA\x82\xCC foo "[..], b"\xFA\x4A\x87\x9A"].concat();
    let dir = tree(&[("bin", b"\x00\x01foo\xff\xfe\x00"), ("doc.txt", &doubled)]);
    let (found, summary) = run(&query(dir.path(), "foo"));
    assert_eq!((found.len(), summary.binary), (1, 1));
    assert_eq!(found[0].name, "doc.txt");
}

/// 使う人がどの保管庫にも決めたもの。`/` から始まるものは、起動した所ではなく、作業ツリーのいちばん上から数える。
#[test]
fn what_the_user_ignores_is_counted_from_the_top() {
    let dir = tree(&[("build/a", b""), ("sub/build/a", b""), ("docs/tmp", b""), ("a.log", b"")]);
    fs::create_dir(dir.path().join(".git")).expect("dir");
    let top = crate::repository::without_links(dir.path());
    let home = tempfile::tempdir().expect("dir");
    let list = crate::repository::without_links(home.path()).join("ignore");
    fs::write(&list, "/build\ndocs/tmp\n*.log\n").expect("write");
    let check = |list: Option<&std::path::Path>, expected: [bool; 4]| {
        let ignored = host::ignored::Ignored::of(&top, list);
        let all = [("build", true), ("sub/build", true), ("docs/tmp", false), ("a.log", false)];
        assert_eq!(all.map(|(name, is_dir)| ignored.has(&top.join(name), is_dir)), expected, "{list:?}");
    };
    check(Some(&list), [true, false, true, true]);
    check(Some(&home.path().join("none")), [false; 4]);
    check(None, [false; 4]);
    check(Some(&crate::repository::like_a_share(&list)), [false; 4]);
}
