//! リンクをたどるときに、行き先を確かめる。

use std::fs;
use std::path::Path;

use host::local::{Found, followed, followed_by, read};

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

/// 途中のフォルダがネットワークの上を指していても、触る前にやめる。触るだけで、相手に認証情報が渡る。
#[test]
fn a_link_to_a_network_is_never_touched() {
    let root = std::env::temp_dir().ancestors().last().expect("root").to_owned();
    for to in [r"\\host\share", "//host/share"] {
        for way in ["far", "far/a", "far/a/b.txt", "near/a", "near/../near/a"] {
            let mut touched = Vec::new();
            let found = followed_by(&root.join(way), |at| {
                touched.push(at.to_owned());
                Some(match at.file_name()?.to_str()? {
                    "far" => Found::Link(to.into()),
                    "near" => Found::Link("far".into()),
                    _ => Found::Itself,
                })
            });
            assert_eq!(found, None, "{way}");
            assert!(touched.iter().all(|at| at.parent() == Some(&root)), "{touched:?}");
        }
        assert_eq!(followed_by(Path::new(to), |at| panic!("{}", at.display())), None);
    }
}

/// リンクの先は、リンクのあるフォルダから数える。`..` は、たどった先のフォルダの上。
#[test]
fn targets_are_counted_from_the_link() {
    let root = std::env::temp_dir().ancestors().last().expect("root").to_owned();
    let links = [("a/link", root.join("b/c")), ("a/up", "../d".into()), ("a/here", "x".into())];
    let follow = |way: &str| {
        followed_by(&root.join(way), |at| {
            let link = links.iter().find(|(from, _)| root.join(from) == at);
            Some(link.map_or(Found::Itself, |(_, to)| Found::Link(to.clone())))
        })
    };
    for (way, end) in [("a/link/e", "b/c/e"), ("a/link/../e", "b/e"), ("a/up/e", "d/e"), ("a/here", "a/x")] {
        assert_eq!(follow(way), Some(root.join(end)), "{way}");
    }
}
