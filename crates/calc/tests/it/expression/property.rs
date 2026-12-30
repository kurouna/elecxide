//! 元: elecxzy `utils/calc/expression.property.test.ts`。

use calc::{evaluate, grouped, number, plain};
use proptest::prelude::*;

#[derive(Clone, Debug)]
enum Node {
    Number(f64),
    Negative(Box<Node>),
    Binary(char, Box<Node>, Box<Node>),
}

impl Node {
    fn value(&self) -> f64 {
        match self {
            Self::Number(value) => *value,
            Self::Negative(node) => -node.value(),
            Self::Binary('+', a, b) => a.value() + b.value(),
            Self::Binary('-', a, b) => a.value() - b.value(),
            Self::Binary(_, a, b) => a.value() * b.value(),
        }
    }

    fn write(&self, space: &str) -> String {
        match self {
            Self::Number(value) => plain(*value),
            Self::Negative(node) => format!("-({})", node.write(space)),
            Self::Binary(op, a, b) => format!("({}{space}{op}{space}{})", a.write(space), b.write(space)),
        }
    }
}

fn decimal() -> impl Strategy<Value = f64> {
    // 0 を足して、-0 を 0 にする
    (-1e9..1e9).prop_map(|v: f64| v + 0.)
}

fn node() -> impl Strategy<Value = Node> {
    let leaf = prop_oneof![(-999i32..999).prop_map(f64::from), decimal()].prop_map(Node::Number);
    leaf.prop_recursive(4, 12, 2, |inner| {
        prop_oneof![
            inner.clone().prop_map(|n| Node::Negative(n.into())),
            (prop::sample::select(vec!['+', '-', '*']), inner.clone(), inner)
                .prop_map(|(op, a, b)| Node::Binary(op, a.into(), b.into())),
        ]
    })
}

fn noise() -> impl Strategy<Value = String> {
    let symbols = "0123456789+-*/%^()., &|~!<>abcdefghixyz_×÷１（　\n\t\"$\\\0😀百万";
    prop::collection::vec(prop::sample::select(symbols.chars().collect::<Vec<_>>()), 0..60)
        .prop_map(|cs| cs.into_iter().collect())
}

proptest! {
    #[test]
    fn a_written_tree_has_the_value_of_the_tree(node in node()) {
        let (spaced, tight) = (node.write(" "), node.write(""));
        prop_assume!(spaced.len() < 490);
        prop_assert_eq!(evaluate(&spaced, None), Ok(node.value()));
        prop_assert_eq!(evaluate(&tight, None), Ok(node.value()));
        prop_assert_eq!(evaluate(&format!("({spaced})"), None), Ok(node.value()));
    }

    #[test]
    fn a_number_reads_back_as_written(v in decimal(), n in 0u32..0xff_ffff) {
        prop_assert_eq!(evaluate(&plain(v), None), Ok(v));
        prop_assert_eq!(evaluate(&format!("{n:#x}"), None), Ok(n.into()));
        let shown = number(v);
        prop_assert_eq!(evaluate(&shown, None).map(number), Ok(shown.clone()));
        prop_assert_eq!(evaluate(&grouped(v), None).map(number), Ok(shown));
    }

    #[test]
    fn grouping_does_not_change_an_expression(
        a in 0u64..1_000_000_000_000,
        b in 0u64..1_000_000_000_000,
        op in prop::sample::select(vec!['+', '-', '*']),
    ) {
        let with_commas = format!("{} {op} {}", grouped(a as f64), grouped(b as f64));
        prop_assert_eq!(evaluate(&with_commas, None), evaluate(&format!("{a} {op} {b}"), None));
    }

    #[test]
    fn arguments_are_never_grouped(xs in prop::collection::vec(0u32..1000, 1..6)) {
        let args = xs.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        for (name, expected) in
            [("sum", xs.iter().sum()), ("max", *xs.iter().max().expect("value")), ("min", *xs.iter().min().expect("value"))]
        {
            let called = evaluate(&format!("{name}({args})"), None);
            prop_assert_eq!(called, Ok(f64::from(expected)));
        }
    }

    #[test]
    fn signs_and_order_follow_the_rules_of_arithmetic(
        a in -10_000i32..10_000,
        b in -10_000i32..10_000,
        v in decimal(),
    ) {
        let v = plain(v);
        for (left, right) in [
            (format!("{a}+{b}"), format!("{b}+{a}")),
            (format!("{a}-({b})"), format!("{a}+(-({b}))")),
            (format!("-({v})"), format!("0-({v})")),
            (format!("abs({v})"), format!("abs(-({v}))")),
        ] {
            prop_assert_eq!(evaluate(&left, None).map(number), evaluate(&right, None).map(number));
        }
        prop_assert_eq!(evaluate(&format!("{a}/0"), None), Err("Division by zero".into()));
    }

    #[test]
    fn a_stray_character_never_yields_an_answer(
        n in 0u32..999,
        c in prop::sample::select("あ😀@#\"\0ー―".chars().collect::<Vec<_>>()),
    ) {
        let input = format!("{n}{c}{n}");
        prop_assert!(evaluate(&input, None).is_err());
    }

    #[test]
    fn any_input_ends_in_a_finite_value_or_a_reason(input in noise(), answer in any::<Option<f64>>()) {
        match evaluate(&input, answer) {
            Ok(value) => prop_assert!(value.is_finite()),
            Err(reason) => prop_assert!(!reason.is_empty()),
        }
    }
}
