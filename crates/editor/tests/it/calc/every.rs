//! 登録したコマンドのすべてに、同じ約束を確かめる。足したコマンドも、ここで必ず見る。

use editor::Prefix;
use testkit::Harness;

use super::{NO_NUMBERS, NOT_RECTANGULAR, killed, rectangle, select_all};

/// 選択が無くても使えるもの。
const FREE: &[&str] = &["calc", "calc-eval-region", "calc-random"];
/// 数でないものを読むもの。
const NOT_NUMERIC: &[&str] = &[
    "calc-hex-region",
    "calc-binary-region",
    "calc-octal-region",
    "calc-decimal-region",
    "calc-manuscript-region",
];

fn commands() -> Vec<&'static str> {
    let h = Harness::default();
    let all: Vec<_> = h.editor.commands().iter().map(|c| c.name).collect();
    all.into_iter().filter(|name| *name == "calc" || name.starts_with("calc-")).collect()
}

fn on_regions() -> impl Iterator<Item = &'static str> {
    commands().into_iter().filter(|name| !FREE.contains(name))
}

/// 尋ねられたら `typed` と答える。
fn run(h: &mut Harness, command: &str, prefix: Option<Prefix>, typed: &str) {
    h.editor.execute(command, prefix, Vec::new(), &mut h.host);
    h.settle();
    if h.editor.prompt().is_some() {
        h.keys("C-a C-k").type_text(typed).keys("Enter");
    }
    if h.editor.prompt().is_some() {
        h.keys("C-g");
    }
}

#[test]
fn a_selection_is_needed_before_asking() {
    assert_eq!(commands().len(), 46);
    for command in on_regions() {
        let mut h = Harness::new("10 20|");
        let message = h.command(command).message().to_owned();
        assert_eq!(message, "The mark is not set now, or the region is empty.", "{command}");
        assert_eq!((h.editor.prompt(), h.text().as_str()), (None, "10 20"), "{command}");
    }
}

#[test]
fn numbers_are_needed_before_asking() {
    for command in on_regions().filter(|name| !NOT_NUMERIC.contains(name)) {
        for text in ["hello world", "no numbers at all", "😀😀"] {
            let mut h = select_all(text);
            assert_eq!(h.command(command).message(), NO_NUMBERS, "{command}");
            assert_eq!((h.editor.prompt(), h.text().as_str()), (None, text), "{command}");
        }
    }
}

#[test]
fn whatever_would_write_refuses_a_read_only_buffer() {
    let mut writers = Vec::new();
    for command in commands() {
        for prefix in [None, Some(Prefix::Universal(4))] {
            for text in ["0.5 360 12", "0xFF", "1+2", "7 7 7"] {
                let mut h = select_all(text);
                run(&mut h, command, prefix, "3");
                if h.text() == text {
                    continue;
                }
                writers.push(command);
                let mut h = select_all(text);
                h.command("read-only-mode");
                run(&mut h, command, prefix, "3");
                assert_eq!((h.message(), h.text().as_str()), ("Buffer is read-only", text), "{command}");
            }
        }
    }
    writers.dedup();
    assert_eq!(writers, commands(), "どのコマンドも、前置引数があれば書く");
}

#[test]
fn rewriting_a_rectangle_is_refused() {
    for command in on_regions() {
        let mut h = select_all("0.5 360 0xFF");
        run(&mut h, command, None, "3");
        if h.text() == "0.5 360 0xFF" {
            continue;
        }
        for text in ["aaa 7\nbbb 8", "aaa 1+2\nbbb 3+4"] {
            let mut h = rectangle(text);
            assert_eq!(h.command(command).message(), NOT_RECTANGULAR, "{command}");
            assert_eq!((h.editor.prompt(), h.text().as_str()), (None, text), "{command}");
        }
    }
}

#[test]
fn broken_input_never_breaks_the_editor() {
    let long = format!("1.{}", "3".repeat(20_000));
    let texts = [
        "0",
        &long,
        "abc 😀 --- \n",
        "0 0 0",
        "1/0 2/0 0/0",
        "1e999 1e308 9e307百万",
        "9007199254740991 9007199254740990",
        "-0 0 0",
        "1e308 1e308 -1e308",
        "-1e308 1e308 -1e308",
        "1e-308 1e308 1e-308",
        "1e400 1/3",
        "1e999 5",
        "1e-320 2e-320 3",
        "9007199254740993 9007199254740991 2",
        "1/0 0/0 1/3",
        "1,2,3,, 4..5 --6",
        "3百万 9e307百万 千",
        "0x 0xZ 0b2 0o9",
        "😀1😀2😀3",
        "\n\n1\n\n2\n",
        "٣ ５ Ⅴ 五",
        "-1 -2 -3",
        "0.1 0.10 .1",
    ];
    let prefixes = [
        (None, "3"),
        (Some(Prefix::Universal(4)), "1e308"),
        (Some(Prefix::Number(-5)), "-0.5"),
        (Some(Prefix::Number(3)), "ans"),
    ];
    for text in texts {
        let mut h = Harness::default();
        for command in commands() {
            for (i, (prefix, typed)) in prefixes.into_iter().enumerate() {
                h.open(&format!("{command}{i}"), &format!("¦{text}|"));
                run(&mut h, command, prefix, typed);
                assert_eq!(h.editor.buffer().text().structure_errors(), Vec::<String>::new());
                assert_eq!(h.editor.prompt(), None, "{command}");
                // 計算できなかったことは、数ではなく理由で伝える
                let shown = format!("{} {} {}", h.message(), h.text(), killed(&h));
                for broken in ["Infinity", "NaN", "inf"] {
                    assert!(!shown.contains(broken), "{command} {text}: {shown}");
                }
            }
        }
    }
}

#[test]
fn a_broken_answer_never_breaks_the_editor() {
    let nines = "9".repeat(600);
    let mut h = Harness::default();
    for command in commands() {
        for (i, typed) in ["0", "-1", "1e999", "((((", "1/0", &nines, ""].into_iter().enumerate() {
            h.open(&format!("{command}{i}"), "¦10 20 30|");
            run(&mut h, command, None, typed);
            assert_eq!(h.editor.prompt(), None, "{command}");
        }
        h.open(command, "¦1.5 2.5 3|");
        run(&mut h, command, Some(Prefix::Number(1_000_000_000)), "3");
        assert_eq!(h.editor.prompt(), None, "{command}");
    }
}

#[test]
fn a_large_selection_is_handled() {
    let text = (0..20_000).map(|i| (i % 97 + 1).to_string()).collect::<Vec<_>>().join(" ");
    for command in commands() {
        let mut h = select_all(&text);
        run(&mut h, command, None, "3");
        assert!(!h.message().is_empty(), "{command}");
    }
}
