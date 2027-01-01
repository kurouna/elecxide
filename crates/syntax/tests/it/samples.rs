//! 言語ごとの見本 (`tests/samples`) の色と見出し。見本は、ファイルの名前から言語を決める。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use proptest::prelude::*;
use style::Face;
use syntax::Document;
use text::Text;

/// 言語・色・見出し。色は、語が見本に初めて出てくる所のもの。見出しの深さは `>` の数。
const EXPECTED: &[(&str, &str, &str)] = &[
    ("Batch", "注釈=comment / set=keyword / app=string / goto=keyword / other.bat=function", "target :end"),
    (
        "C",
        "注釈=comment / #define=keyword / LIMIT=constant / Point=type / add=function / return=keyword / 日本=string / 2=number",
        "struct Point / enum Color / type Spot / fn add / fn find",
    ),
    (
        "C++",
        "注釈=comment / namespace=keyword / app=type / Shape=type / area=function / 1.5=number / largest=function / edge=function / 日本=string",
        "mod app / >class Shape / >>fn Shape / >>fn area / >fn largest / fn app::Shape::edge",
    ),
    (
        "C#",
        "注釈=comment / using=keyword / IShape=type / Area=function / Name=property / Max=function / 1=number / 日本=string",
        "mod App / >interface IShape / >>fn Area / >class Circle / >>property Name / >>fn Circle / >>fn Area / >enum Color / >class Point",
    ),
    ("CMake", "注釈=comment / set=function / app=string / function=keyword / add=function", "fn add"),
    (
        "CSS",
        "注釈=comment / @media=keyword / min-width=property / 10=number / box=property / hover=attribute / calc=function",
        "rule @media (min-width: 10px) / >rule .box > a:hover / rule #top / rule @keyframes spin",
    ),
    (
        "Dart",
        "注釈=comment / import=keyword / Circle=type / area=function / 1.5=number / 日本=string / null=constant",
        "class Circle / >fn Circle / >fn area / enum Color / trait Named / >fn name / fn main",
    ),
    ("Diff", "index=comment / a/x b=comment / @@=function / -old=removed / +new=added", "file b/x"),
    ("Dockerfile", "注釈=comment / FROM=keyword / RUN=keyword / 8080=number", "stage build"),
    (
        "Emacs Lisp",
        "注釈=comment / defvar=keyword / 10=number / app-add=function / 日本=string / nil=constant",
        "const app-limit / fn app-add / macro app-when",
    ),
    ("GLSL", "注釈=comment / uniform=keyword / vec3=type / main=function / 1.0=number", "fn main"),
    (
        "Go",
        "注釈=comment / package=keyword / Point=type / 10=number / Area=property / Println=function / 日本=string / nil=constant",
        "struct Point / interface Shape / const Limit / fn Area / fn main",
    ),
    (
        "GraphQL",
        "注釈=comment / type=keyword / Point=type / id=property / 10=number / RED=constant / Find=function",
        "type Point / enum Color / fn Find",
    ),
    (
        "Haskell",
        "注釈=comment / module=keyword / Color=type / add=function / 日本=string / 10=number",
        "type Color / class Shape / >fn area / fn add",
    ),
    (
        "HTML",
        "注釈=comment / html=constant / title=tag / &amp;=constant / box=property / color=property / const=keyword / 10=number / id=attribute / top=string",
        "h1 題 &amp; 名 / h1 大 きい / >h2 小さい",
    ),
    (
        "Java",
        "注釈=comment / package=keyword / Circle=type / LIMIT=constant / 10=number / area=function / 日本=string",
        "class Circle / >fn Circle / >fn area / >interface Inner / >>fn run / >enum Color",
    ),
    (
        "JavaScript",
        "注釈=comment / import=keyword / LIMIT=constant / 10=number / Circle=type / area=function / div=tag",
        "class Circle / >fn area / fn main",
    ),
    (
        "JSON",
        "注釈=comment / name=property / 日本=string / 10=number / true=constant",
        "key name / key size / key ready / key more",
    ),
    (
        "Julia",
        "注釈=comment / module=keyword / Point=type / add=function / 日本=string / 10=number",
        "mod App / >struct Point / >fn add",
    ),
    (
        "Kotlin",
        "注釈=comment / package=keyword / まとめ=comment / class=keyword / Circle=type / area=function / 1.5=number / LIMIT=constant / 日本=string / \\n=constant",
        "class Circle / >fn area / >object companion / object Registry / >fn find / interface Shape / type Name / fn main",
    ),
    (
        "Less",
        "注釈=comment / @wide=keyword / box=property / hover=attribute / margin=property",
        "rule .box / >rule &:hover / >rule .inner",
    ),
    (
        "Lisp",
        "注釈=comment / defun=keyword / add=function / 日本=string / 10=number / nil=constant / :key=constant",
        "fn add / fn when-x",
    ),
    (
        "Lua",
        "注釈=comment / local=keyword / 日本=string / add=function / nil=constant / 10=number",
        "fn add / fn app.find",
    ),
    ("Makefile", "注釈=comment / gcc=string / include=keyword", "target all"),
    (
        "Markdown",
        "大事=emphasis / 強い=strong / code=code / 先=link / 二=emphasis / fn main=code / 小さい題=heading / 表=strong / d=code",
        "h1 題 *大事* な / >h2 小さい題",
    ),
    ("Nginx", "注釈=comment / 4=number / http=keyword / example.com=string", ""),
    ("Nix", "注釈=comment / let=keyword / name=property / 日本=string / 10=number / true=constant", ""),
    (
        "Objective-C",
        "注釈=comment / @interface=keyword / Circle=type / area=function / 1.5=number / main=function / 日本=string",
        "interface Circle / >fn area / impl Circle / >fn area / fn main",
    ),
    (
        "PHP",
        "注釈=comment / namespace=keyword / Shape=type / area=function / 10=number / 日本=string / null=constant",
        "mod App / interface Shape / >fn area / class Circle / >fn area / trait Named / fn main",
    ),
    (
        "PowerShell",
        "注釈=comment / $greeting=variable / 日本=string / function=keyword / Get-Point=function / 10=number / Circle=type",
        "fn Get-Point / class Circle / >fn Area",
    ),
    ("Properties", "注釈=comment / name=property / app=string", ""),
    (
        "Protocol Buffers",
        "注釈=comment / message=keyword / Point=type / 1=number / returns=keyword",
        "struct Point / enum Color / service Finder / >fn Find",
    ),
    (
        "Python",
        "注釈=comment / import=keyword / 10=number / Circle=type / area=function / None=constant / 日本=string",
        "class Circle / >fn area / fn main",
    ),
    (
        "R",
        "注釈=comment / add=function / function=keyword / 日本=string / 10=number / TRUE=constant",
        "fn add",
    ),
    (
        "Ruby",
        "注釈=comment / require=function / json=string / module=keyword / Circle=type / 10=number / area=function / radius=variable / nil=constant",
        "mod App / >class Circle / >>fn area / >>fn find",
    ),
    (
        "Rust",
        "注釈=comment / use=keyword / LIMIT=constant / 10=number / Point=type / area=function / 日本=string",
        "const LIMIT / struct Point / impl Point / >fn area / fn main",
    ),
    (
        "Scala",
        "注釈=comment / package=keyword / Shape=type / area=function / 1.5=number / 日本=string / null=constant",
        "trait Shape / >fn area / class Circle / >fn area / object Main / >fn main",
    ),
    (
        "Sass",
        "注釈=comment / 続き=comment / @use=keyword / base=string / $wide=variable / 10px=number / !default=keyword / round=function / border-radius=property / %card=tag / box=property / color=property / #fff=string / &=tag / :hover=attribute / calc=function / @extend=keyword / main=tag",
        "rule =round($r) / rule %card / rule .box / >rule &:hover / >rule .inner / >rule main p",
    ),
    (
        "SCSS",
        "注釈=comment / $wide=variable / @mixin=keyword / round=function / border-radius=property / box=property / width=property",
        "rule @mixin round($r) / rule .box / >rule &:hover / >rule .inner",
    ),
    (
        "Shell",
        "注釈=comment / 日本=string / add=function / function=keyword / if=keyword",
        "fn add / fn find",
    ),
    (
        "SQL",
        "注釈=comment / CREATE=keyword / points=type / id=property / count=function / 日本=string / 10=number",
        "table points / view names",
    ),
    (
        "Swift",
        "注釈 /* 入れ子 */ の続き=comment / import=keyword / Foundation=type / @MainActor=attribute / final=keyword / Circle=type / 1.5=number / nil=constant / area=function / 面積=comment / print=function / 日本=string / \\(=punctuation / ??=operator / 後ろ=string / \\n=constant / そのまま=string",
        "class Circle / >fn area / >fn show",
    ),
    (
        "Vue",
        "setup=attribute / 'vue'=string / const=keyword / number=type / 足す=comment / 一覧=comment / div=tag / v-if=attribute / &&=operator / length=property / 安い=string / 高い=string / trim=function / {{=punctuation / padding=property / #ff8800=string",
        "",
    ),
    (
        "Svelte",
        "interface=keyword / Item=type / $props=function / true=constant / 一覧=comment / svelte:head=tag / #if=keyword / button=tag / disabled=attribute / 'on'=string / onclick=attribute / #each=keyword / on:select=attribute / detail=property / :else=keyword / :else if=keyword / @html=keyword / /if=keyword / color=property",
        "",
    ),
    (
        "Verilog",
        "`timescale=keyword / 1ns=number / 数える=comment / module=keyword / counter=type / WIDTH=variable / wire=type / 行 */=comment / state_t=type / (* keep *)=attribute / posedge=keyword / state_tx=variable / 8'hFF=number / $display=function / full %d=string / \\n=constant / u_adder=function / endmodule=keyword",
        "",
    ),
    (
        "F#",
        "図形=comment / 内 *) 続き=comment / [<Struct>]=attribute / Circle=type / Radius=type / float=type / PI=property / 2.0=number / 'a'=string / 日本=string / {{そのまま}}=string / ToUpper=function / C:\\dir\\=string / None=type / Some=type / 生 \"の\" 文字=string / reduce=function",
        "",
    ),
    (
        "OCaml",
        "内 *) 続き=comment / Printf=type / struct=keyword / string=type / [@@deriving=attribute / ~unit:=property / *.=operator / 'a=type / 日本=string / '\\n'=string / そのまま \"x\" |} まだ=string / true=constant / exists=function",
        "",
    ),
    (
        "Crystal",
        "図形=comment / http=string / @[Link=attribute / Circle=type / getter=keyword / initialize=function / @radius=property / :round=constant / area?=function / each=property / 日本=string / #{=punctuation / 内=string / /a\"b/i=string / one two=string / 長い=string / 1.5f64=number / nil=constant",
        "",
    ),
    (
        "Nim",
        "図形=comment / 続き=comment / Circle=type / float=type / area=function / {.=attribute / result=constant / 3.14=number / count=function / ..<=operator / 日本=string / {{そのまま}}=string / 'x'=string / 10'u8=number / C:\\dir\\=string / 生 \"の\" 文字=string / nil=constant",
        "",
    ),
    (
        "CoffeeScript",
        "図形=comment / 複数の行=comment / class=keyword / Circle=type / constructor:=property / @radius=property / 無し=string / super=keyword / 日本=string / #{=punctuation / 内=string / 後=string / isnt=keyword / null=constant / match=property / /a\"b/i=string / 1.5=number / 長い=string / unless=keyword / Circle::=type",
        "",
    ),
    (
        "Apache",
        "転送=comment / RewriteEngine=keyword / On=constant / %{HTTPS}=constant / $1=constant / [L,R=301]=attribute / <IfModule=tag / max-age=string / 404=number / granted=constant",
        "",
    ),
    (
        "TOML",
        "注釈=comment / title=property / 日本=string / package=type / 10=number / true=constant",
        "key package / key bin",
    ),
    (
        "TSX",
        "注釈=comment / type=keyword / Name=type / string=type / id=attribute / 10=number / div=tag",
        "type Name / fn View",
    ),
    (
        "TypeScript",
        "注釈=comment / import=keyword / Shape=type / 1.5=number / main=function / null=constant / 日本=string",
        "interface Shape / type Name / enum Color / class Circle / fn main",
    ),
    ("VHDL", "注釈=comment / library=keyword / counter=type / 10=number", "entity counter / impl rtl"),
    ("XML", "注釈=comment / project=tag / app=string", ""),
    (
        "YAML",
        "注釈=comment / name=property / 10=number / true=constant / 日本=string",
        "key name / key size / key ready / key steps / >key with",
    ),
    (
        "Perl",
        "注釈=comment / use=keyword / App::Point=type / 10=number / area=function / 説明=comment / 日本=string / 本文=string",
        "mod App::Point / fn area / mod main / fn show",
    ),
    (
        "Groovy",
        "注釈=comment / package=keyword / Shape=type / LIMIT=property / 10=number / Math=variable / max=function / 日本=string / null=constant",
        "interface Shape / >fn area / class Circle / >fn area / enum Color / fn show",
    ),
    (
        "Vim",
        "注釈=comment / set=keyword / number=constant / limit=variable / 10=number / Add=function / 日本=string / show=function / BufRead=constant",
        "fn s:Add / fn app#show",
    ),
    (
        "Elixir",
        "注釈=comment / defmodule=keyword / App.Point=type / 説明=comment / 10=number / area=function / nil=constant / 日本=string / :ok=constant",
        "mod App.Point / >fn area / >fn show / >macro twice / trait App.Shape / >fn edge / impl App.Shape / >fn edge",
    ),
    (
        "Erlang",
        "注釈=comment / module=keyword / area=function / LIMIT=constant / 10=number / point=type / name=property / Name=variable / 日本=string",
        "mod app / macro LIMIT / struct point / type color / fn area / fn show",
    ),
    (
        "Clojure",
        "注釈=comment / ns=keyword / app.core=type / :require=constant / 10=number / add=function / 説明=string / nil?=function / Shape=type / println=function",
        "mod app.core / const limit / fn add / macro when-x / interface Shape / struct Circle",
    ),
    (
        "INI",
        "注釈=comment / name=property / app=string / window=type / 大きさ=comment / 日本=string",
        "key window / key key.map",
    ),
    (
        "LaTeX",
        "注釈=comment / \\documentclass=keyword / a4paper=attribute / article=string / amsmath=string / 題=heading / 強い=strong / \\alpha=function / 大事=emphasis / knuth=constant / itemize=type / +=operator / one=constant",
        "part 部 / >section 題 \\textbf{強い} / >>section 小さい / >section 次",
    ),
    (
        "AsciiDoc",
        "題=heading / toc=property / 注釈=comment / 強い=strong / 大事=emphasis / code=code / https://example.com=link / source,rust=attribute / fn main=code / もっと小さい=heading",
        "h1 題 / >h2 小さい題 / >>h3 もっと小さい / >h2 次",
    ),
    (
        "Conf",
        "注釈=comment / HOST=property / example.com=string / window=type / 終わり=comment",
        "key window",
    ),
];

fn samples() -> BTreeMap<&'static str, String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
    let files = std::fs::read_dir(dir).expect("samples").map(|entry| entry.expect("entry").path());
    let read = |path: &Path| std::fs::read_to_string(path).expect("sample").replace("\r\n", "\n");
    files.map(|path| (editor::Language::of_path(&path).name, read(&path))).collect()
}

/// `word` が初めて出てくる所の、いちばん手前の色。
fn face(faces: &[(std::ops::Range<usize>, Face)], source: &str, word: &str) -> Option<Face> {
    let start = source.find(word)?;
    let covers = |r: &std::ops::Range<usize>| r.start <= start && start + word.len() <= r.end;
    faces.iter().rfind(|(range, _)| covers(range)).map(|(_, face)| *face)
}

#[test]
fn every_language_has_a_sample() {
    let known: BTreeSet<_> = syntax::languages().collect();
    assert_eq!(samples().into_keys().collect::<BTreeSet<_>>(), known);
    assert_eq!(EXPECTED.iter().map(|(name, ..)| *name).collect::<BTreeSet<_>>(), known);
}

/// 見本を読んだもの。
fn read(name: &str, source: &str) -> Document {
    let mut document = Document::new(name).unwrap_or_else(|| panic!("{name}"));
    assert!(document.update(source.into(), None, &|| false));
    document
}

#[test]
fn words_get_their_meaning_in_every_language() {
    let samples = samples();
    let mut wrong = Vec::new();
    for (name, colors, _) in EXPECTED {
        let source = &samples[name];
        let faces = read(name, source).faces(0..source.len());
        assert!(faces.is_sorted_by_key(|(range, _)| range.start), "{name}");
        for color in colors.split(" / ") {
            let (word, wanted) = color.rsplit_once('=').expect("word=color");
            let found = face(&faces, source, word).map(Face::name);
            if found != Some(wanted) {
                wrong.push(format!("{name}: {word} is {found:?}, not {wanted}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn declarations_and_headings_are_listed_in_every_language() {
    let samples = samples();
    for (name, _, expected) in EXPECTED {
        let source = &samples[name];
        let found = syntax::outline_of_lines(name, &source.as_str().into(), &|| false)
            .or_else(|| read(name, source).outline(&|| false));
        assert_eq!(found.is_some(), syntax::has_outline(name), "{name}");
        let shown = |s: &syntax::Symbol| format!("{}{} {}", ">".repeat(s.depth), s.kind, s.name);
        let found: Vec<_> = found.iter().flatten().map(shown).collect();
        assert_eq!(found.join(" / "), *expected, "{name}");
    }
}

/// 打っている途中の本文は、いつも壊れている。
fn edits() -> impl Strategy<Value = Vec<(prop::sample::Index, usize, String)>> {
    let marks = ["日", "\"\"\"", "'''", "```", "/*", "<!--", "<<EOF\n", "{{", "))", "\n\n    ", "---\n"];
    let piece = prop_oneof!["[ -~\n\t]{0,4}", prop::sample::select(marks.map(str::to_owned).to_vec())];
    prop::collection::vec((any::<prop::sample::Index>(), 0..30usize, piece), 1..8)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    /// どの言語の、どう壊れた本文でも、色と見出しは文字の境界に付き、始まりの順に並ぶ。
    #[test]
    fn broken_text_is_read_in_every_language(edits in edits()) {
        for (name, source) in samples() {
            let mut text = Text::from(source.as_str());
            let mut document = read(name, &source);
            for (at, len, with) in &edits {
                let at = at.index(text.len() + 1);
                let range = text.clip(at..(at + len).min(text.len()));
                let changes: Vec<_> = text.edit(&[(range, with.as_str())]).changes().copied().collect();
                document.update(text.clone(), Some(&changes), &|| false);
            }
            let is_inside = |r: &std::ops::Range<usize>| {
                r.start <= r.end && r.end <= text.len() && text.floor(r.start) == r.start && text.floor(r.end) == r.end
            };
            let faces = document.faces(0..text.len());
            prop_assert!(faces.iter().all(|(range, _)| is_inside(range)), "{name}");
            prop_assert!(faces.is_sorted_by_key(|(range, _)| range.start), "{name}");
            let outline = document.outline(&|| false).unwrap_or_default();
            prop_assert!(outline.iter().all(|symbol| is_inside(&symbol.range)), "{name}");
        }
    }
}
