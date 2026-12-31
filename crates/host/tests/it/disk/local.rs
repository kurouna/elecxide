//! リンクをたどるときに、行き先を確かめる。

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use host::local::{self, End, Found, end_by, end_of, followed, has_no_links, read};

use crate::repository::link_folder;

#[test]
fn links_on_the_way_are_followed() {
    let dir = tempfile::tempdir().expect("dir");
    let dir = &followed(dir.path()).expect("the folder itself");
    fs::create_dir_all(dir.join("real/in")).expect("folder");
    fs::write(dir.join("real/in/a.txt"), "a").expect("write");
    link_folder(&dir.join("one"), &dir.join("real"));
    link_folder(&dir.join("two"), &dir.join("one"));
    let real = dir.join("real").join("in").join("a.txt");
    for way in ["real/in/a.txt", "one/in/a.txt", "two/in/a.txt", "two/in/../in/./a.txt"] {
        assert_eq!(followed(&dir.join(way)).as_ref(), Some(&real), "{way}");
    }
    assert_eq!(read(&followed(&dir.join("two/in/a.txt")).expect("file"), 9).as_deref(), Some("a"));
    assert_eq!(followed(&dir.join("two/none")), None);
}

#[test]
fn links_in_a_circle_lead_nowhere() {
    let dir = tempfile::tempdir().expect("dir");
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    fs::create_dir(&b).expect("folder");
    link_folder(&a, &b);
    fs::remove_dir(&b).expect("remove");
    link_folder(&b, &a);
    assert_eq!((followed(&a), followed(&a.join("c"))), (None, None));
}

/// 作る前に、作る所までの道を確かめる。
#[test]
fn what_is_missing_is_made_where_the_links_lead() {
    let dir = tempfile::tempdir().expect("dir");
    let dir = &followed(dir.path()).expect("the folder itself");
    fs::create_dir(dir.join("real")).expect("folder");
    link_folder(&dir.join("one"), &dir.join("real"));
    let missing = |way: &str| end_of(&dir.join(way));
    assert_eq!(missing("one/new"), End::Missing(dir.join("real").join("new")));
    assert_eq!(missing("one/new/in/it"), End::Missing(dir.join("real").join("new").join("in").join("it")));
    assert_eq!(missing("one"), End::There(dir.join("real")));
    // 行き先の無くなったリンクは、直すのを使う人に任せる
    fs::remove_dir(dir.join("real")).expect("remove");
    assert_eq!((missing("one"), missing("one/new")), (End::Elsewhere, End::Elsewhere));
}

/// 確かめた先と、OS がそのままの書き方で開くものは、同じもの。
#[test]
fn what_is_checked_is_what_the_system_opens() {
    let dir = tempfile::tempdir().expect("dir");
    let dir = &followed(dir.path()).expect("the folder itself");
    for place in ["a/target/in", "b"] {
        fs::create_dir_all(dir.join(place)).expect("folder");
        fs::write(dir.join(place).join("../x.txt"), place).expect("write");
    }
    link_folder(&dir.join("b").join("link"), &dir.join("a").join("target").join("in"));
    fs::write(dir.join("b/x.txt"), "beside the link").expect("write");
    for way in ["b/link/../x.txt", "b/link/in/../../x.txt", "b/./x.txt"] {
        let way = dir.join(way);
        let found = followed(&way).and_then(|at| fs::read(at).ok());
        assert_eq!(found, fs::read(&way).ok(), "{}", way.display());
    }
}

fn top() -> PathBuf {
    std::env::temp_dir().ancestors().last().expect("root").to_owned()
}

/// 途中のフォルダがネットワークの上を指していても、触る前にやめる。触るだけで、相手に認証情報が渡る。
#[test]
fn a_link_to_a_network_is_never_touched() {
    let root = top();
    for to in [r"\\host\share", "//host/share", r"\\?\UNC\host\share", r"\\.\UNC\host\share"] {
        for way in ["far", "far/a", "far/a/b.txt", "near/a", "near/../near/a", "none/../far/a", "far/none"] {
            let mut touched = Vec::new();
            let end = end_by(&root.join(way), |at| {
                touched.push(at.to_owned());
                Ok(match at.file_name().and_then(|name| name.to_str()).expect("name") {
                    "far" => Found::Link(to.into()),
                    "near" => Found::Link("far".into()),
                    "none" => return Err(ErrorKind::NotFound.into()),
                    _ => Found::Itself,
                })
            });
            assert_eq!(end, End::Elsewhere, "{way}");
            assert!(touched.iter().all(|at| at.parent() == Some(&root)), "{touched:?}");
        }
        assert_eq!(end_by(Path::new(to), |at| panic!("{}", at.display())), End::Elsewhere);
    }
}

/// `links` のほかは、ふつうのファイルとフォルダ。
fn follow(links: &[(&str, &Path)], way: &str) -> End {
    let root = top();
    end_by(&root.join(way), |at| -> io::Result<Found> {
        let link = links.iter().find(|(from, _)| root.join(from) == at);
        Ok(link.map_or(Found::Itself, |(_, to)| Found::Link(to.to_path_buf())))
    })
}

/// リンクの先は、リンクのあるフォルダから数える。`..` は、たどった先のフォルダの上。
#[test]
fn targets_are_counted_from_the_link() {
    let root = top();
    let links = [("a/link", &*root.join("b/c")), ("a/up", "../d".as_ref()), ("a/here", "x".as_ref())];
    // Windows は `..` を、リンクをたどる前に畳む
    let over = if cfg!(windows) { "a/e" } else { "b/e" };
    for (way, end) in [("a/link/e", "b/c/e"), ("a/link/../e", over), ("a/up/e", "d/e"), ("a/here", "a/x")] {
        assert_eq!(follow(&links, way), End::There(root.join(end)), "{way}");
    }
}

/// どこから数えるかが決まらないものは、たどらない。
#[test]
fn only_absolute_paths_are_followed() {
    for path in ["a", "../a", ""] {
        assert_eq!(end_by(Path::new(path), |at| panic!("{}", at.display())), End::Elsewhere, "{path}");
    }
}

/// 長いパスは、頭に `\\?\` が付いて返る。この PC のドライブなら、ネットワークの上ではない。
#[cfg(windows)]
#[test]
fn long_forms_of_a_drive_are_followed() {
    let links = [("a", Path::new(r"\\?\C:\b\c")), ("d", Path::new("C:b")), ("e", Path::new(r"\f"))];
    let root = top();
    assert_eq!(follow(&links, "a/x"), End::There(r"\\?\C:\b\c\x".into()));
    // フォルダに割り当てたドライブ
    let volume = r"\\?\Volume{12345678-0000-0000-0000-100000000000}\";
    let end = Path::new(volume).join("x").join("y");
    assert_eq!(follow(&[("v", Path::new(volume))], "v/x/y"), End::There(end));
    assert_eq!(follow(&links, "d/x"), End::Elsewhere, "今いるフォルダで行き先が変わる");
    assert_eq!(follow(&links, "e/x"), End::There(root.join("f").join("x")));
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("a.txt"), "a").expect("write");
    let long = fs::canonicalize(dir.path().join("a.txt")).expect("the long form");
    assert!(long.to_string_lossy().starts_with(r"\\?\"));
    assert_eq!(read(&followed(&long).expect("found"), 9).as_deref(), Some("a"));
}

/// どれほど深くても落ちない。やめるように言われたら、確かめられなかったことになる。
#[test]
fn deep_folders_are_looked_through() {
    let dir = tempfile::tempdir().expect("dir");
    let top = fs::canonicalize(dir.path()).expect("the long form");
    // パスの長さの上限は、macOS で 1024 バイト、Linux で 4096 バイト
    let depth = if cfg!(windows) { 2000 } else { 400 };
    let deep: PathBuf = std::iter::once(top.clone()).chain((0..depth).map(|_| "a".into())).collect();
    fs::create_dir_all(&deep).expect("folders");
    let small = std::thread::Builder::new().stack_size(256 * 1024);
    let link = dir.path().join("a").join("link");
    let looked = small.spawn(move || {
        assert!(has_no_links(&top, &|| false));
        assert!(!has_no_links(&top, &|| true), "やめた");
        link_folder(&link, link.parent().expect("a folder"));
        !has_no_links(&top, &|| false)
    });
    assert!(looked.expect("thread").join().expect("狭いスタックで足りる"), "リンクがある");
}

/// 見た後に伸びたものも、限りの無いものも、決めた長さまでしか読まない。
#[test]
fn no_more_than_the_limit_is_read() {
    let read = |bytes: &[u8], limit| local::read_within(bytes, limit).expect("read");
    assert_eq!(read(b"abc", 3), Some(b"abc".to_vec()));
    assert_eq!(read(b"abc", 2), None);
    assert_eq!((read(b"", 0), read(b"a", 0)), (Some(Vec::new()), None));
    assert_eq!(read(b"abc", u64::MAX), Some(b"abc".to_vec()));
    assert!(local::read_within(std::io::repeat(b'x'), 5).expect("read").is_none());
}
