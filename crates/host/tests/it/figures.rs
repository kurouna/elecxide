//! 文書に書かれた画像のファイル。元: elecxzy `components/previews/MarkdownPreview.dom.test.ts`

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use constants::preview::MAX_PICTURE_BYTES;
use document::{Fetch, Figure, Picture, PictureFormat, PictureSource, Unseen};
use host::local;
use host::worker::preview::figures::{Folder, load};

use crate::repository::link_folder;

fn png(width: u32) -> Vec<u8> {
    [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..], &width.to_be_bytes(), &5u32.to_be_bytes(), &[8, 6, 0, 0, 0]]
        .concat()
}

/// `docs/` の中の文書と、その周りの画像。
fn shelf() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().expect("temp dir");
    let docs = root.path().join("docs");
    fs::create_dir_all(docs.join("img")).expect("dir");
    for (name, width) in [("docs/a.png", 1), ("docs/img/b c.png", 2), ("top.png", 3), ("docs/写真.png", 4)]
    {
        fs::write(root.path().join(name), png(width)).expect("write");
    }
    fs::write(docs.join("a.svg"), "<svg width='6' height='5'><image href='//host/a'/></svg>").expect("write");
    fs::write(docs.join("text.png"), "text").expect("write");
    (root, docs)
}

fn fetch(docs: &Path, source: &str) -> Result<Arc<Picture>, Unseen> {
    Folder(Some(docs)).fetch(source, None).shown
}

#[test]
fn pictures_are_found_from_the_document() {
    let (root, docs) = shelf();
    let whole = root.path().join("top.png").display().to_string();
    let url = format!("file:///{}", whole.replace('\\', "/").trim_start_matches('/'));
    for (source, width) in [
        ("a.png", 1.),
        ("./img/b%20c.png", 2.),
        ("img/../a.png?raw=true#x", 1.),
        ("../top.png", 3.),
        ("写真.png", 4.),
        (&whole, 3.),
        (&url, 3.),
        ("a.svg", 6.),
    ] {
        let picture = fetch(&docs, source).unwrap_or_else(|e| panic!("{source}: {e:?}"));
        assert_eq!(picture.width, width, "{source}");
        // 写真の中身は、見せるときまで持たない
        assert_eq!(matches!(picture.source, PictureSource::File(_)), source != "a.svg", "{source}");
        let bytes = load(&picture).expect("bytes");
        assert!(!String::from_utf8_lossy(&bytes).contains("host"), "{source}");
    }
}

#[test]
fn a_picture_written_in_the_document_is_read() {
    let gif = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    let picture = fetch(Path::new("C:/none"), gif).expect("a picture");
    assert_eq!((picture.format, picture.width), (PictureFormat::Gif, 1.));
    // 大文字でも、折り返してあっても、同じもの
    let (kind, text) = gif.split_once(',').expect("data");
    let folded = text.replace("AAAA", "AA\n  AA");
    for source in [
        format!("DATA:Image/GIF;BASE64,{text}"),
        format!("{kind},{folded}\n"),
        // 1 バイトの余りには `==` が付く
        format!("{kind},{text}Ow==\n"),
        format!("{kind},{text}Ow= = "),
        format!("{kind},{text}Ow"),
    ] {
        assert_eq!(fetch(Path::new("C:/none"), &source).expect(&source).format, PictureFormat::Gif);
    }
    assert!(fetch(Path::new("C:/none"), &format!("{kind},Ow=={text}")).is_err());
    for source in ["data:image/png;base64,AAAA", "data:image/png,x", "data:;base64,!!", "data:"] {
        assert!(matches!(fetch(Path::new("C:/none"), source), Err(Unseen::Broken(_))), "{source}");
    }
}

/// 動く GIF は何十 MB にもなる。最初のコマだけなら、すぐ読める。
#[test]
fn a_huge_animation_is_shown_by_its_first_frame() {
    let (_root, docs) = shelf();
    let sized = |name: &str, head: &[u8]| {
        let file = fs::File::create(docs.join(name)).expect("create");
        std::io::Write::write_all(&mut &file, head).expect("write");
        file.set_len(60_000_000).expect("len");
    };
    let gif = b"GIF89a\x01\0\x01\0\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0";
    sized("big.gif", gif);
    let picture = fetch(&docs, "big.gif").expect("a picture");
    assert_eq!(load(&picture), Some([&gif[..], b"\x3b"].concat()));
    sized("big.png", &png(9));
    assert!(fetch(&docs, "big.png").is_err(), "ほかの形式は、すべて読むことになる");
}

/// 開いただけで、ほかの PC に名乗ったり、知らせたりしない。
#[test]
fn nothing_is_fetched_from_elsewhere() {
    let (_root, docs) = shelf();
    let start = Instant::now();
    for source in [
        "https://example.com/a.png",
        "//example.com/a.png",
        r"\\host\share\a.png",
        "%5C%5Chost/share/a.png",
        "file://host/share/a.png",
        "ftp://example.com/a.png",
        "",
    ] {
        assert_eq!(fetch(&docs, source).expect_err(source), Unseen::Elsewhere, "{source}");
    }
    // 共有の上の文書は、使う人が開いたもの。それでも、画像は自分からは読みに行かない
    assert!(fetch(Path::new(r"\\host\share"), "a.png").is_err());
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
}

#[test]
fn what_cannot_be_shown_is_told() {
    let (_root, docs) = shelf();
    for source in ["none.png", "img", "text.png", "a.png/b.png", "NUL", "CON", "COM1.png"] {
        let Err(Unseen::Broken(reason)) = fetch(&docs, source) else { panic!("{source}") };
        assert!(reason.contains(source), "{reason}");
    }
    assert!(matches!(Folder(None).fetch("a.png", None).shown, Err(Unseen::Elsewhere)), "場所の無い文書");
}

/// リンクの先は、触らないと分からない。
#[test]
fn links_are_not_followed() {
    let (root, docs) = shelf();
    let (from, to) = (docs.join("away"), root.path().join("docs").join("img"));
    link_folder(&from, &to);
    assert!(fs::exists(from.join("b c.png")).expect("exists"));
    assert!(matches!(fetch(&docs, "away/b c.png"), Err(Unseen::Broken(_))));
    // 文書を開いた道の途中のリンクは、使う人が選んだもの
    assert!(fetch(&from, "b c.png").is_ok());
    assert!(local::open_at(&docs, &docs.join("a.png")).is_some());
}

/// 見つけてから見せるまでに、途中のフォルダがリンクに替わる。
#[test]
fn a_folder_that_became_a_link_is_not_followed() {
    let (root, docs) = shelf();
    let picture = fetch(&docs, "img/b c.png").expect("a picture");
    assert!(load(&picture).is_some());
    let away = root.path().join("away");
    fs::rename(docs.join("img"), &away).expect("rename");
    link_folder(&docs.join("img"), &away);
    assert!(fs::exists(docs.join("img/b c.png")).expect("exists"));
    assert_eq!(load(&picture), None);
}

/// 見つけた後で、描けないほど大きなものや、別の形式に替わる。
#[test]
fn a_file_that_changed_is_measured_again() {
    let (_root, docs) = shelf();
    let picture = fetch(&docs, "a.png").expect("a picture");
    fs::write(docs.join("a.png"), png(9)).expect("write");
    assert_eq!(load(&picture), Some(png(9)));
    for bytes in [png(60_000), b"GIF89a\x01\0\x01\0\0\0\0".to_vec(), Vec::new()] {
        fs::write(docs.join("a.png"), bytes).expect("write");
        assert_eq!(load(&picture), None);
    }
    // 上限を超えたら、途中まで読んだものを渡さない
    let grown = fs::File::create(docs.join("a.png")).expect("create");
    std::io::Write::write_all(&mut &grown, &png(1)).expect("write");
    for (len, is_shown) in [(MAX_PICTURE_BYTES as u64, true), (MAX_PICTURE_BYTES as u64 + 1, false)] {
        grown.set_len(len).expect("len");
        assert_eq!(load(&picture).map(|bytes| bytes.len() as u64), is_shown.then_some(len));
    }
    drop(grown);
    fs::remove_file(docs.join("a.png")).expect("remove");
    assert_eq!(load(&picture), None);
}

#[test]
fn an_unchanged_file_is_not_read_again() {
    let (_root, docs) = shelf();
    let again = |known: &Figure, source: &str| Folder(Some(&docs)).fetch(source, Some(known));
    for source in ["a.png", "a.svg"] {
        let first = Folder(Some(&docs)).fetch(source, None);
        let second = again(&first, source);
        let (Ok(a), Ok(b)) = (&first.shown, &second.shown) else { panic!("{first:?} {second:?}") };
        assert!(Arc::ptr_eq(a, b));
        let new = if source == "a.png" { png(70) } else { b"<svg width='70' height='5'/>".to_vec() };
        fs::write(docs.join(source), [new, b" ".to_vec()].concat()).expect("write");
        assert_eq!(again(&first, source).shown.expect("a picture").width, 70., "{source}");
    }
    // 同じ書き方でも、文書の場所が変われば、別のファイル
    let first = Folder(Some(&docs)).fetch("a.png", None);
    assert!(Folder(Some(&docs.join("img"))).fetch("a.png", Some(&first)).shown.is_err());
}

/// 文書を開いた道の途中のリンクは、画像の側が大文字と小文字を違えて書いてあっても、使う人が選んだもの。
#[test]
fn the_way_to_the_document_is_known_in_any_case() {
    let (root, docs) = shelf();
    let from = root.path().join("Away");
    link_folder(&from, &docs);
    let other = root.path().join("aWAY").join("a.png");
    assert!(fetch(&from, &from.join("a.png").to_string_lossy()).is_ok());
    assert_eq!(fetch(&from, &other.to_string_lossy()).is_ok(), platform::IGNORE_PATH_CASE);
    // その先のリンクは、やはりたどらない
    link_folder(&docs.join("more"), &docs.join("img"));
    assert!(fetch(&from, &root.path().join("aWAY/more/b c.png").to_string_lossy()).is_err());
}
