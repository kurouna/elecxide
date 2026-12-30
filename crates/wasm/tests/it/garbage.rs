//! 何を渡されても落ちない。

use plugin::Brake;
use proptest::prelude::*;

use crate::{describe, input, load, plugin};

/// 終わることの分かっている命令だけを、でたらめに並べる。
fn body() -> impl Strategy<Value = String> {
    let step = prop_oneof![
        any::<i32>().prop_map(|n| format!("(drop (i32.load (i32.const {n})))")),
        (any::<i32>(), any::<i32>())
            .prop_map(|(at, n)| format!("(i32.store (i32.const {at}) (i32.const {n}))")),
        (0i32..70_000, 0i32..70_000)
            .prop_map(|(at, n)| format!("(i32.store (i32.const {at}) (i32.const {n}))")),
        any::<i32>().prop_map(|n| format!("(drop (memory.grow (i32.const {n})))")),
        (0i32..3, 0i32..3).prop_map(|(a, b)| format!("(drop (i32.div_s (i32.const {a}) (i32.const {b})))")),
        (any::<i32>(), any::<i32>(), any::<i32>())
            .prop_map(|(a, b, n)| format!("(memory.copy (i32.const {a}) (i32.const {b}) (i32.const {n}))")),
    ];
    let end = prop_oneof![
        any::<i64>().prop_map(|n| format!("(i64.const {n})")),
        (0u64..140_000, 0u64..140_000)
            .prop_map(|(at, len)| format!("(i64.const {})", crate::packed(at, len))),
        Just("unreachable".to_owned()),
    ];
    (prop::collection::vec(step, 0..6), end).prop_map(|(steps, end)| steps.concat() + &end)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn any_bytes_are_loaded_or_refused(
        bytes in prop::collection::vec(any::<u8>(), 0..200),
        is_module in any::<bool>(),
    ) {
        let head = if is_module { &b"\0asm\x01\0\0\0"[..] } else { b"" };
        _ = describe([head, &bytes].concat());
    }

    /// 正しいファイルの一部が壊れたもの。まっさらなでたらめより、奥まで進む。
    #[test]
    fn a_damaged_file_is_loaded_or_refused(at in 0usize..2000, with in any::<u8>()) {
        let mut wat = crate::saying("{}").into_bytes();
        let at = at % wat.len();
        wat[at] = with;
        _ = describe(&wat);
    }

    #[test]
    fn a_program_that_does_anything_returns(body in body(), text in ".{0,20}") {
        let program = load(plugin(r#"{"edits":[]}"#, &body)).expect("the module is well formed");
        _ = program.describe(&Brake::default());
        _ = program.run(&input(&text), &Brake::default());
    }
}
