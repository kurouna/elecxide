//! ファイル名と、コマンドで決まるモード。

use editor::Language;
use testkit::Harness;

fn mode_of(name: &str) -> &'static str {
    let mut h = Harness::default();
    h.open(name, "|");
    h.editor.buffer().language.name
}

#[test]
fn a_file_name_decides_the_mode() {
    for (name, mode) in [
        ("a.rs", "Rust"),
        ("A.RS", "Rust"),
        ("setup.bat", "Batch"),
        ("php.ini", "INI"),
        ("Dockerfile", "Dockerfile"),
        ("makefile", "Makefile"),
        // 名前のほうが、拡張子より先に決める
        ("CMakeLists.txt", "CMake"),
        ("nginx.conf", "Nginx"),
        ("a.conf", "Conf"),
        (".vimrc", "Vim"),
        ("a.mjs", "JavaScript"),
        ("a.cts", "TypeScript"),
        ("a.pyi", "Python"),
        ("a.gemspec", "Ruby"),
        ("a.csproj", "XML"),
        ("a.webmanifest", "JSON"),
        ("a.hxx", "C++"),
        ("a.zsh", "Shell"),
        ("a.phtml", "PHP"),
        ("a.cljc", "Clojure"),
        ("a.tese", "GLSL"),
        ("a.svh", "Verilog"),
        ("Containerfile", "Dockerfile"),
        ("GNUmakefile", "Makefile"),
        (".gvimrc", "Vim"),
        (".editorconfig", "INI"),
        (".env", "Conf"),
        ("notes.txt", "Text"),
        ("unknown", "Text"),
    ] {
        assert_eq!(mode_of(name), mode, "{name}");
    }
}

#[test]
fn a_mode_is_chosen_by_its_name() {
    let mut h = Harness::new("a|");
    h.command("python-mode");
    assert_eq!((h.message(), h.editor.buffer().language.name), ("Mode: Python", "Python"));
    assert_eq!(h.keys("M-;").text(), "# a");
    h.command("cpp-mode");
    assert_eq!(h.editor.buffer().language.name, "C++");
    h.command("fundamental-mode");
    assert_eq!(h.editor.buffer().language.name, "Text");
}

/// `COMMANDLIST.md` の「メジャーモード」の表にある名前。
#[test]
fn every_mode_of_the_list_can_be_called() {
    let names = "fundamental text c cpp csharp clojure coffee coffeescript crystal dart elixir emacs-lisp erlang \
        fsharp go groovy haskell java julia kotlin lisp lua nim objc ocaml perl php python r ruby rust scala swift \
        javascript typescript bash bat powershell vim markdown adoc asciidoc html latex svg xml css less sass scss json yaml \
        toml ini conf properties graphql protobuf sql diff cmake makefile dockerfile nix nginx apache glsl verilog vhdl";
    let mut reached = std::collections::BTreeSet::new();
    for name in names.split_whitespace() {
        let mut h = Harness::new("|");
        h.command(&format!("{name}-mode"));
        let mode = h.editor.buffer().language.name;
        assert_eq!(h.message(), format!("Mode: {mode}"), "{name}");
        reached.insert(mode);
    }
    // 別名は `coffee` と `coffeescript` のように、同じモードになる
    assert!(reached.len() + 8 > names.split_whitespace().count(), "{reached:?}");
}

/// 注釈の記号は、選んだ行に付けて、そのまま外せる。
#[test]
fn every_language_takes_its_comments_off_again() {
    for language in Language::all() {
        let mut h = Harness::new("¦a\n  b|\n");
        h.command(&format!("{}-mode", mode_name(language)));
        let has_marks = language.line_comment.is_some() || language.block_comment.is_some();
        h.command("comment-dwim");
        assert_eq!(h.text() != "a\n  b\n", has_marks, "{}: {}", language.name, h.text());
        h.command("mark-whole-buffer").command("comment-dwim");
        assert_eq!(h.text(), "a\n  b\n", "{}", language.name);
    }
}

/// 言語のモードにするコマンドの、`-mode` の前。
fn mode_name(language: &Language) -> String {
    let h = Harness::default();
    let names = h.editor.commands().iter().filter_map(|c| c.name.strip_suffix("-mode").map(str::to_owned));
    let is_right = |name: &String| {
        let mut h = Harness::new("|");
        h.command(&format!("{name}-mode")).message() == format!("Mode: {}", language.name)
    };
    names.collect::<Vec<_>>().into_iter().find(is_right).unwrap_or_else(|| panic!("{}", language.name))
}
