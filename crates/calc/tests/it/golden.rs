//! elecxzy の実装を実際に動かして作った、入力と答えの表 (`golden.tsv`) と比べる。
//!
//! 答えは `golden.py` が、倍精度を使わない別の計算で確かめた。elecxzy が誤っていた所は、正しい答えに直してある。
//!
//! 入力は、elecxzy の試験に出る文字列すべてと、でたらめに作った式・数の並び。1 行が「種類、入力、答え」の JSON で、
//! `null` は、答えが無いこと。

use calc::{Base, Column};
use serde_json::{Value, json};

const TABLE: &str = include_str!("golden.tsv");

fn floats(input: &Value) -> Vec<f64> {
    input.as_array().expect("values").iter().map(|v| v.as_f64().expect("value")).collect()
}

fn values(text: &str) -> Vec<f64> {
    calc::numbers(text).iter().map(|n| n.value).collect()
}

/// 表の書き換えは、変わったものだけがある。
fn rewritten(text: &str, column: impl Fn(&[f64]) -> Column) -> Value {
    let found = calc::numbers(text);
    let Ok(column) = column(&values(text)) else { return Value::Null };
    let rewrite = calc::rewrite(text, &found, |i, _| column[i].filter(|v| v.is_finite()).map(calc::number));
    super::apply(text, &rewrite.edits).into()
}

fn converted(text: &str, base: Base) -> Value {
    let edits = calc::convert(text, base).edits;
    json!([super::apply(text, &edits), edits.len()])
}

fn answer(kind: &str, input: &Value) -> Value {
    let text = input.as_str().unwrap_or_default();
    let one = input.as_f64().unwrap_or_default();
    match kind {
        "evaluate" => {
            calc::evaluate(text, None).map_or(Value::Null, |v| json!([v, calc::number(v), calc::describe(v)]))
        }
        "extract" => {
            let (line, at) = (input[0].as_str().expect("line"), input[1].as_u64().expect("at") as usize);
            let found = calc::extract_at(line, at, None);
            found.map_or(Value::Null, |f| json!([f.range.start, line[f.range]]))
        }
        "numbers" => json!(values(text)),
        "convert2" => converted(text, Base::Binary),
        "convert8" => converted(text, Base::Octal),
        "convert10" => converted(text, Base::Decimal),
        "convert16" => converted(text, Base::Hexadecimal),
        "summary" => calc::Statistics::of(&floats(input)).map_or(Value::Null, |s| s.summary().into()),
        "report" => calc::Statistics::of(&floats(input)).map_or(Value::Null, |s| s.report().into()),
        "percentages" => rewritten(text, calc::percentages),
        "differences" => rewritten(text, calc::differences),
        "cumulative" => rewritten(text, calc::cumulative),
        "z_scores" => rewritten(text, calc::z_scores),
        "rounded2" => rewritten(text, |v| calc::rounded(v, 2)),
        "residues7" => rewritten(text, |v| calc::residues(v, 7.)),
        "scaled1_1" => rewritten(text, |v| calc::scaled(v, 1.1)),
        "tsubo" => rewritten(text, calc::tsubo),
        "square_meters" => rewritten(text, calc::square_meters),
        "tax_included10" => rewritten(text, |v| calc::tax_included(v, 10.)),
        "tax_excluded8" => rewritten(text, |v| calc::tax_excluded(v, 8.)),
        "withholding" => rewritten(text, calc::withholding),
        "manuscript" => {
            let m = calc::manuscript(text);
            let basis = if m.is_japanese { "japanese" } else { "english" };
            json!([m.characters, m.paragraphs, m.sheets, m.minutes, basis])
        }
        "rational" => calc::rationals(text).map_or(Value::Null, |r| {
            calc::Rational::sum(&r).map_or(Value::Null, |sum| sum.to_string().into())
        }),
        "gcd" => calc::gcd(&floats(input)).map_or(Value::Null, Value::from),
        "lcm" => calc::lcm(&floats(input)).map_or(Value::Null, Value::from),
        "theory" => calc::number_theory(&floats(input)).into(),
        "returns" => calc::returns(&floats(input)).map_or(Value::Null, |r| json!([r.total, r.per_period])),
        "volatility" => calc::volatility(&floats(input)).map_or(Value::Null, Value::from),
        "sequence" => calc::sequence(&floats(input)).map_or(Value::Null, |s| {
            json!([format!("{:?}", s.pattern).split(' ').next().unwrap_or_default().to_lowercase(), s.next])
        }),
        "identify" => json!(calc::identify(one)),
        "continued" => calc::ContinuedFraction::of(one).to_string().into(),
        "fraction" => calc::to_fraction(one).map_or(Value::Null, |(n, d)| json!([n, d])),
        "factorize" => calc::factorize(one).map_or(Value::Null, |f| json!(f.primes)),
        "binomial" => {
            let args = floats(input);
            calc::binomial(args[0], args[1]).map_or(Value::Null, |n| n.to_string().into())
        }
        "inverse" => {
            let args = floats(input);
            calc::inverse(args[0], args[1]).map_or(Value::Null, Value::from)
        }
        "loan" => {
            let args = floats(input);
            let loan = calc::loan(args[0], args[1], args[2]);
            loan.map_or(Value::Null, |l| json!([l.monthly, l.total, l.interest, l.months]))
        }
        other => panic!("{other} を知らない"),
    }
}

/// 三角関数などの最後の 1 桁は、OS の計算の仕方で変わる。
fn is_same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().expect("number"), b.as_f64().expect("number"));
            a == b || (a - b).abs() <= 4. * f64::EPSILON * a.abs().max(b.abs())
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_same(a, b))
        }
        _ => a == b,
    }
}

#[test]
fn the_answers_are_those_of_elecxzy() {
    let mut wrong = Vec::new();
    for line in TABLE.lines() {
        let row: Vec<Value> = line.split('\t').map(|s| serde_json::from_str(s).expect("json")).collect();
        let (kind, input, wanted) = (row[0].as_str().expect("kind"), &row[1], &row[2]);
        let got = answer(kind, input);
        if !is_same(&got, wanted) {
            wrong.push(format!("{kind} {input}\n    答え {got}\n    正解 {wanted}"));
        }
    }
    let shown = wrong.iter().take(60).map(String::as_str).collect::<Vec<_>>().join("\n");
    assert!(wrong.is_empty(), "{} 件\n{shown}", wrong.len());
}
