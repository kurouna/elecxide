use plugin::Runtime;
use wasm::Wasm;

use crate::{load, saying};

#[test]
fn both_forms_of_a_module_are_read() {
    let wasm = Wasm::new().expect("engine");
    let reads = |extension| wasm.reads(extension);
    assert!(reads("wasm") && reads("wat") && reads("WASM"));
    assert!(!reads("ts") && !reads("") && !reads("wasmx"));
    assert!(load(saying("{}")).is_ok());
    assert!(load(b"\0asm\x01\0\0\0").is_ok(), "空のモジュールも、形は正しい");
}

/// 外の関数は 1 つも渡さない。何を欲しがったかを、すべて挙げる。
#[test]
fn a_module_that_wants_anything_from_outside_is_refused() {
    let wat = r#"(module
      (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))
      (import "env" "memory" (memory 1)))"#;
    let said = load(wat).expect_err("imports");
    assert!(said.contains("wasi_snapshot_preview1.fd_write, env.memory"), "{said}");
}

/// 分け合うメモリと 2 つ目のメモリは、上限の外で増えうる。
#[test]
fn memories_that_escape_the_limit_are_refused() {
    let plain = crate::saying("{}");
    assert!(load(&plain).is_ok());
    let shared = plain.replace(r#"(export "memory") 2"#, r#"(export "memory") 2 2 shared"#);
    let second = plain.replace("(memory (export", "(memory 1) (memory (export");
    for wat in [shared, second] {
        assert_ne!(wat, plain);
        assert!(load(&wat).is_err(), "{wat}");
    }
}

#[test]
fn what_is_not_a_module_is_refused_with_a_reason() {
    for file in [
        &b""[..],
        b"\0asm",
        b"\0asm\x01\0\0\0\xff\xff",
        b"hello",
        b"(module (func (result i32)))",
        b"\xff\xfe",
    ] {
        let said = load(file).expect_err("broken");
        assert!(!said.is_empty());
    }
    let said = load("(module\n  (fnc))").expect_err("a misspelling");
    assert!(said.contains(":2:"), "行が分かる: {said}");
}

/// 部品の形 (Component Model) は、約束の形と違う。
#[test]
fn a_component_is_refused() {
    assert!(load("(component)").is_err());
}

/// 別のスレッドで動かせる。
#[test]
fn a_program_moves_between_threads() {
    let program = load(saying("{}")).expect("module");
    std::thread::spawn(move || drop(program)).join().expect("thread");
}

/// 書き方の説明に載せたものが、そのまま動く。
#[test]
fn the_example_in_the_guide_works() {
    let guide = include_str!("../../../../docs/PLUGINS.md");
    let (_, rest) = guide.split_once("```wat\n").expect("an example");
    let (wat, _) = rest.split_once("```").expect("its end");
    assert_eq!(crate::describe(wat).expect("manifest").commands[0].name, "greet");
    for text in ["", &"あ\n".repeat(100_000)] {
        let output = crate::run(wat, text).expect("result");
        assert_eq!(output.edits[0].text, "Hi!");
    }
}

/// 深い入れ子を読んでも、スタックを使い切らない。使い切ると、編集器ごと落ちる。
#[test]
fn deep_nesting_does_not_use_up_the_stack() {
    let deep = 200_000;
    assert!(load("(".repeat(deep)).is_err());
    assert!(load(format!("(module (func {}", "(block ".repeat(deep))).is_err());
    let nested =
        |open: &str, close: &str, deep: usize| open.repeat(deep) + "(i32.const 1)" + &close.repeat(deep);
    _ = load(format!("(module (func (drop {})))", nested("(i32.eqz ", ")", deep)));
    // ブロックは、深さの 2 乗の時間が掛かる
    _ = load(format!("(module (func (drop {})))", nested("(block (result i32) ", ")", 20_000)));
}

/// 欲しがるものが多くても、知らせは短い。
#[test]
fn only_the_first_imports_are_named() {
    let imports: String = (0..3000).map(|n| format!("(import \"env\" \"f{n}\" (func))")).collect();
    let said = load(format!("(module {imports})")).expect_err("imports");
    assert!(
        said.contains("env.f0, ") && said.contains("and 2995 more") && !said.contains("env.f5"),
        "{said}"
    );
}
