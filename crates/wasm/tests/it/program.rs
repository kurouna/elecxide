use std::time::{Duration, Instant};

use constants::plugin::{MAX_MANIFEST_BYTES, MAX_MEMORY_BYTES, MAX_OUTPUT_BYTES, MAX_TABLES};
use plugin::{Brake, Edit, Output};

use crate::{describe, input, load, packed, plugin, run, saying};

/// 止まらないことを見つけるためだけの待ち時間。
const LIMIT: Duration = Duration::from_secs(120);

#[test]
fn a_plugin_describes_itself_and_answers() {
    let wat = saying(r#"{"edits":[{"text":"hi"}],"message":"done"}"#);
    let manifest = describe(&wat).expect("manifest");
    assert_eq!((manifest.name.as_str(), manifest.commands[0].name.as_str()), ("Test", "test"));
    let expected = Output {
        edits: vec![Edit { range: None, text: "hi".into() }],
        message: Some("done".into()),
        ..Output::default()
    };
    assert_eq!(run(&wat, "abc"), Ok(expected));
}

/// 渡した JSON が、`alloc` の返した所に、言ったとおりの長さで置かれている。
#[test]
fn the_input_is_written_where_it_asked() {
    let echo =
        "(i64.or (i64.shl (i64.extend_i32_u (local.get 0)) (i64.const 32)) (i64.extend_i32_u (local.get 1)))";
    let said = run(plugin("", echo), "abc").expect_err("the input is not a result");
    assert!(said.contains(r#"unknown field "command""#), "{said}");
}

/// 呼ぶたびにまっさら。前の回に覚えたことは残らない。
#[test]
fn nothing_is_remembered_between_calls() {
    let count = r#"
      (i32.store (i32.const 8) (i32.add (i32.load (i32.const 8)) (i32.const 1)))
      (if (i32.gt_u (i32.load (i32.const 8)) (i32.const 1)) (then unreachable))
      (i64.const 4398046511106)"#;
    let program = load(plugin("{}", count)).expect("module");
    for _ in 0..3 {
        assert_eq!(program.run(&input(""), &Brake::default()), Ok(Output::default()));
    }
}

#[test]
fn a_missing_or_misshapen_function_is_named() {
    let whole = saying("{}");
    for (name, shape) in [
        ("abi", "() -> i32"),
        ("alloc", "(i32) -> i32"),
        ("describe", "() -> i64"),
        ("run", "(i32, i32) -> i64"),
    ] {
        let said = describe(whole.replace(&format!(r#"(export "{name}")"#), "")).expect_err(name);
        assert!(said.contains(&format!("{name}: {shape}")), "{said}");
    }
    let said = describe(whole.replace(r#"(export "memory")"#, "")).expect_err("memory");
    assert!(said.contains("memory"), "{said}");
    let other = r#"(func (export "abi") (result i64) (i64.const 1))"#;
    let said = describe(whole.replace(r#"(func (export "abi") (result i32) (i32.const 1))"#, other));
    assert!(said.expect_err("shape").contains("abi"));
}

#[test]
fn another_abi_is_refused_before_anything_else_is_asked() {
    let wat = saying("{}").replace("(i32.const 1))", "(i32.const 2))").replace(r#"(export "run")"#, "");
    let said = describe(wat).expect_err("abi 2");
    assert!(said.contains("ABI 2"), "{said}");
}

#[test]
fn a_crash_is_an_error() {
    for (body, said) in [
        ("unreachable", "crashed (unreachable)"),
        ("(drop (i32.div_u (i32.const 1) (i32.const 0))) (i64.const 0)", "crashed"),
        ("(drop (i32.load (i32.const -4))) (i64.const 0)", "crashed"),
        ("(call 3 (local.get 0) (local.get 1))", "ran out of stack"),
    ] {
        let got = run(plugin("", body), "").expect_err(body);
        assert!(got.contains(said), "{body}: {got}");
    }
    let start = saying("{}").replace("(memory (export", "(start 4) (func unreachable) (memory (export");
    let start = start.replace("(start 4) (func unreachable)", "(start $s) (func $s unreachable)");
    assert!(describe(start).expect_err("start").contains("crashed"));
}

#[test]
fn a_place_outside_its_memory_is_an_error() {
    for (at, len) in [(0, 200_000), (200_000, 1), (u64::from(u32::MAX), u64::from(u32::MAX) & 0xff_ffff)] {
        let said = run(plugin("", &format!("(i64.const {})", packed(at, len))), "").expect_err("outside");
        assert!(said.contains("outside its memory"), "{at} {len}: {said}");
    }
    let said = run(plugin("", &format!("(i64.const {})", packed(0, MAX_OUTPUT_BYTES as u64 + 1))), "");
    assert!(said.expect_err("large").contains("over"));
    let far = saying("{}").replace("(result i32) (i32.const 8192)", "(result i32) (i32.const -8)");
    assert!(run(far, "abc").expect_err("alloc").contains("alloc"));
}

#[test]
fn what_is_not_text_is_an_error() {
    let wat = saying("xx").replace(r#""xx""#, r#""\ff\fe""#);
    assert!(run(wat, "").expect_err("bytes").contains("UTF-8"));
    assert!(run(saying("garbage"), "").expect_err("words").contains("not valid JSON"));
}

/// 上限を越える前に止まり、わけが分かる。
#[test]
fn a_hungry_plugin_is_stopped() {
    let eat = "(loop (drop (memory.grow (i32.const 256))) (br 0)) (i64.const 0)";
    let said = run(plugin("", eat), "").expect_err("memory");
    assert!(said.contains(&format!("{} MB", MAX_MEMORY_BYTES >> 20)), "{said}");
    let start = saying("{}").replace(r#"(export "memory") 2"#, r#"(export "memory") 60000"#);
    let said = run(start, "").expect_err("at the start");
    assert!(said.contains(&format!("{} MB", MAX_MEMORY_BYTES >> 20)), "OS が断ったのではない: {said}");
    let table = saying("{}").replace("(memory (export", "(table 1000000 funcref) (memory (export");
    assert!(run(table, "").expect_err("table").contains("table"));
    let tables = |n: usize| {
        saying("{}").replace("(memory (export", &("(table 1 funcref) ".repeat(n) + "(memory (export"))
    };
    assert!(run(tables(MAX_TABLES), "").is_ok());
    assert!(run(tables(MAX_TABLES + 1), "").is_err());
}

/// ブレーキを引けば止まる。同じエンジンの、ほかの呼び出しは止めない。
#[test]
fn an_endless_plugin_stops_when_its_own_brake_is_pulled() {
    let program = load(plugin("", "(loop (br 0)) (i64.const 0)")).expect("module");
    let start = |brake: &Brake| {
        let (program, brake) = (program.clone(), brake.clone());
        std::thread::spawn(move || program.run(&input(""), &brake))
    };
    let (mine, other) = (Brake::default(), Brake::default());
    let (running, running_other) = (start(&mine), start(&other));
    let stop = |brake: &Brake, running: std::thread::JoinHandle<_>| {
        let limit = Instant::now() + LIMIT;
        while !running.is_finished() {
            assert!(Instant::now() < limit, "止まらない");
            brake.pull();
            std::thread::sleep(Duration::from_millis(5));
        }
        running.join().expect("no panic")
    };
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(stop(&other, running_other), Err("It was stopped".into()));
    std::thread::sleep(Duration::from_millis(50));
    assert!(!running.is_finished(), "ほかのブレーキで止まった");
    assert_eq!(stop(&mine, running), Err("It was stopped".into()));
}

#[test]
fn an_endless_start_stops_too() {
    let wat = saying("{}").replace("(memory (export", "(start $s) (func $s (loop (br 0))) (memory (export");
    let program = load(wat).expect("module");
    let brake = Brake::default();
    let pulled = brake.clone();
    let running = std::thread::spawn(move || program.describe(&pulled));
    let limit = Instant::now() + LIMIT;
    while !running.is_finished() {
        assert!(Instant::now() < limit, "止まらない");
        brake.pull();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(running.join().expect("no panic").is_err());
}

/// 始める前に 1 度だけ引かれていても止まる。
#[test]
fn a_brake_pulled_before_the_start_stops_it() {
    let endless = "(start $s) (func $s (loop (br 0))) (memory (export";
    let (brake, (said, heard)) = (Brake::default(), std::sync::mpsc::channel());
    brake.pull();
    std::thread::spawn(move || {
        let ran = load(plugin("", "(loop (br 0)) (i64.const 0)")).expect("module").run(&input(""), &brake);
        let described =
            load(saying("{}").replace("(memory (export", endless)).expect("module").describe(&brake);
        _ = said.send((ran.is_err(), described.is_err()));
    });
    assert_eq!(heard.recv_timeout(Duration::from_secs(20)), Ok((true, true)));
}

/// 名乗りは短い。実行の答えと同じ大きさまで読むと、読むだけで長く待たせる。
#[test]
fn a_long_description_is_refused() {
    let long = format!("(i64.const {})", packed(0, MAX_MANIFEST_BYTES as u64 + 1));
    let wat = saying("{}");
    let at = wat.find(r#"(export "describe")"#).expect("describe");
    let from = at + wat[at..].find("(i64.const").expect("answer");
    let to = from + wat[from..].find(')').expect("end") + 1;
    let said = describe(format!("{}{long}{}", &wat[..from], &wat[to..])).expect_err("long");
    assert!(said.contains(&format!("over {} KB", MAX_MANIFEST_BYTES >> 10)), "{said}");
}

#[test]
fn a_huge_answer_is_refused() {
    let long = format!("(i64.const {})", packed(0, MAX_OUTPUT_BYTES as u64 + 1));
    assert_eq!(run(plugin("", &long), ""), Err("It returned over 64 MB".into()));
}
