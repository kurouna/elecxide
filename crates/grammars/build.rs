//! C の文法を組み込む。文法を直したときのほかは、`tree-sitter` の道具は要らない。

use std::path::PathBuf;

fn main() {
    let parsers = std::fs::read_dir("parsers").expect("parsers");
    let mut files: Vec<_> = parsers.map(|entry| entry.expect("entry").path()).collect();
    files.retain(|path| path.extension().is_some_and(|e| e == "c"));
    files.sort();
    files.extend(["scanner/scanner.c", "scanner/rules.c"].map(PathBuf::from));
    for folder in ["include", "parsers", "scanner"] {
        println!("cargo:rerun-if-changed={folder}");
    }
    let mut c = cc::Build::new();
    c.std("c11").include("include").flag_if_supported("-utf-8").flag_if_supported("-Wno-unused");
    c.files(files).compile("elecxide-grammars");
}
