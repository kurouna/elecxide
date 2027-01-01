//! ファイルの名前から決まる、大まかな種類。

use std::path::Path;

use editor::FileKind;

#[test]
fn a_name_tells_its_kind() {
    let kinds = [
        (FileKind::Code, "a.rs b.TSX Makefile Dockerfile a.sql a.swift a.h CMakeLists.txt"),
        (FileKind::Markup, "a.html a.xml a.vue a.svelte"),
        (FileKind::Style, "a.css a.scss a.sass a.less"),
        (
            FileKind::Data,
            "a.json Cargo.toml Cargo.lock a.yml a.ini a.properties .gitignore .htaccess nginx.conf a.csv",
        ),
        (FileKind::Document, "README.md a.txt a.adoc a.tex a.diff a.pdf"),
        (FileKind::Shell, "a.sh a.ps1 a.bat"),
        (FileKind::Image, "a.png a.JPG a.svg"),
        (FileKind::Archive, "a.zip a.tar.gz"),
        (FileKind::Other, "LICENSE a.unknown .hidden a. b"),
    ];
    for (kind, names) in kinds {
        for name in names.split(' ') {
            assert_eq!(FileKind::of(&Path::new("some/dir.rs").join(name)), kind, "{name}");
        }
    }
    assert_eq!(FileKind::ALL.len(), kinds.len());
}
