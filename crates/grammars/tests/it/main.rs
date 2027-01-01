//! 字句だけの文法。色は `syntax` で試す。

use proptest::prelude::*;
use tree_sitter::Parser;

/// `languages` を直したら、`scripts/generate-grammars.sh` で `parsers` を作り直す。
#[test]
fn parsers_are_made_from_the_languages() {
    let listed = std::fs::read_to_string("parsers/SOURCES").expect("SOURCES");
    let files = std::fs::read_dir("languages").expect("languages").map(|entry| entry.expect("entry").path());
    let mut made: Vec<_> = files
        .map(|path| {
            let source = std::fs::read(&path).expect("source");
            let name = path.file_name().expect("name").to_string_lossy().into_owned();
            format!("{} {} languages/{name}", cksum(&source), source.len())
        })
        .collect();
    made.sort_by_key(|line| line.rsplit('/').next().map(str::to_owned));
    assert_eq!(made, listed.lines().collect::<Vec<_>>(), "scripts/generate-grammars.sh を動かす");
}

/// POSIX の `cksum`。中身の後に、長さを下の桁から足す。
fn cksum(source: &[u8]) -> u32 {
    let len = source.len().to_le_bytes();
    let used = len.iter().rposition(|b| *b != 0).map_or(0, |at| at + 1);
    let sum = source.iter().chain(&len[..used]).fold(0u32, |sum, byte| {
        let mixed = sum ^ (u32::from(*byte) << 24);
        (0..8).fold(mixed, |sum, _| if sum >> 31 == 1 { (sum << 1) ^ 0x04c1_1db7 } else { sum << 1 })
    });
    !sum
}

proptest! {
    /// どの並びも正しい (tree-sitter が終わりの印に使う、番号 0 の字は除く)。誤りがあると、読み直す所を探すので遅くなり、色も崩れる。
    #[test]
    fn nothing_is_an_error(words in prop::collection::vec(word(), 0..40), tail in "\\PC{0,8}") {
        let source = words.concat() + &tail;
        for (name, language) in grammars::ALL {
            let mut parser = Parser::new();
            parser.set_language(&(*language).into()).expect("language");
            let tree = parser.parse(&source, None).expect("tree");
            prop_assert!(!tree.root_node().has_error(), "{name} {source:?}: {}", tree.root_node().to_sexp());
        }
    }
}

fn word() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "\"",
        "\"\"\"",
        "#\"",
        "\"#",
        "\\(",
        "\\#(",
        "\\",
        "(",
        ")",
        "[",
        "}",
        "/*",
        "*/",
        "//",
        "/",
        "*",
        "\n",
        "\r\n",
        " ",
        "def",
        "type",
        "nonrec",
        "task",
        "automatic",
        "proc",
        "('a, 'b)",
        "func",
        "init",
        "let",
        "self",
        "nil",
        "Type",
        "name",
        "日本",
        "1.5",
        "0x",
        "1e",
        "...",
        "@",
        "@a",
        "#if",
        "#",
        ".",
        "😀",
        "`",
        "$",
        "$0",
        "\\u{41}",
        "\u{a0}",
        "\u{feff}",
        "é",
        "'",
        "{",
        "{|",
        "{a|",
        "|a}",
        "$\"",
        "{{",
        "#{",
        "<<-A",
        "A",
        "%w(",
        "(*",
        "*)",
        "#[",
        "]#",
        "###",
        "///",
        "<",
        "%{",
        "0..<1",
        "`x",
        "$x",
        "[<",
        ">]",
        "@[A",
        "a:",
        "b: ",
        "::",
        "'a",
        "'a'",
        "8'h",
        "~a:",
        "{%",
        "&",
        "=",
        "+",
        "~",
        ">",
        ":",
        ",",
        "%a",
        ":hover",
        "#top",
        "@mixin",
        "@if",
        "and",
        "url(",
        "url(//a)",
        "!default",
        "-",
        ";",
    ])
}
