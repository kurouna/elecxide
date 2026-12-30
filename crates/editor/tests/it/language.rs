//! ファイル名と、コマンドで決まるモード。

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
