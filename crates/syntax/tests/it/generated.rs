//! 元: elecxzy `src/utils/outline/braceOutlineParser.generative.test.ts`
//!
//! 宣言の木を作り、言語ごとの書き方で本文にして、アウトラインが元の木に戻ることを確かめる。期待する値を手で書かない。

use proptest::prelude::*;

use super::outline::outline;

struct Language {
    name: &'static str,
    /// 本文の始まりに要るもの。
    head: &'static str,
    /// いちばん外と、その中の、宣言の始まり。`@` が名前になる。
    open: [&'static str; 2],
    close: &'static str,
    /// 宣言の間にはさむ、宣言ではない行。
    noise: &'static [&'static str],
}

const LANGUAGES: &[Language] = &[
    Language {
        name: "TypeScript",
        head: "",
        open: ["export function @() {", "function @() {"],
        close: "}",
        noise: &[
            "const v = 1;",
            "// function ghost() {",
            "/*\nfunction ghost() {\nclass Ghost {\n*/",
            "const g = `\nfunction ghost() {\n`;",
            "useEffect(() => {\n}, []);",
            "x(/[{(]/);",
        ],
    },
    Language {
        name: "Rust",
        head: "",
        open: ["pub mod @ {", "pub fn @() {"],
        close: "}",
        noise: &[
            "use a::b;",
            "/*\nfn ghost() {\n*/",
            "// fn ghost() {",
            "m!(\"fn ghost() {\");",
            "m! {\n  fn ghost() {}\n}",
        ],
    },
    Language {
        name: "Java",
        head: "",
        open: ["public class @ {", "static class @ {"],
        close: "}",
        noise: &[
            "int v = 1;",
            "/*\nvoid ghost() {\n*/",
            "String s = \"void ghost() {\";",
            "{ xs.forEach(s -> {\n}); }",
        ],
    },
    Language {
        name: "Kotlin",
        head: "",
        open: ["class @ {", "inner class @ {"],
        close: "}",
        noise: &[
            "val v = 1",
            "/*\nfun ghost() {\n*/",
            "val s = \"fun ghost() {\"",
            "init { list.forEach {\n} }",
        ],
    },
    Language {
        name: "Dart",
        head: "",
        open: ["void @() {", "void @() {"],
        close: "}",
        noise: &["int v = 1;", "/*\nvoid ghost() {\n*/", "final s = \"void ghost() {\";"],
    },
    Language {
        name: "C#",
        head: "",
        open: ["public class @ {", "class @ {"],
        close: "}",
        noise: &["int v = 1;", "/*\nvoid Ghost() {\n*/", "string s = \"void Ghost() {\";"],
    },
    Language {
        name: "C++",
        head: "",
        open: ["namespace @ {", "struct @ {"],
        close: "};",
        noise: &[
            "int v = 1;",
            "/*\nvoid ghost() {\n*/",
            "#define V 1",
            "const char *s = \"struct ghost {\";",
        ],
    },
    Language {
        name: "PHP",
        head: "<?php\n",
        open: ["function @() {", "function @() {"],
        close: "}",
        noise: &[
            "$v = 1;",
            "if ($a) { }",
            "/*\nfunction ghost() {\n*/",
            "$s = \"function ghost() {\";",
            "$f = function () use ($v) {\n};",
            "# ghost() {",
        ],
    },
    Language {
        name: "Swift",
        head: "",
        open: ["class @ {", "func @() {"],
        close: "}",
        noise: &[
            "let v = 1",
            "if var a = b { }",
            "/*\nfunc ghost() {\n*/",
            "let s = \"func ghost() { \\(a { $0 })\"",
            "xs.forEach { x in\n}",
            "guard a else {\n}",
            "call(init: 1, class: 2)",
            "let r = x(/[{(]/, #/\\{ \"/#)",
            "for await var x: Int in xs { }",
        ],
    },
    Language {
        name: "CSS",
        head: "",
        open: ["@ {", "@ {"],
        close: "}",
        noise: &["color: red;", "/*\n.ghost {\n*/", "content: \"{\";", "b: url({);"],
    },
    Language {
        name: "SCSS",
        head: "",
        open: ["@ {", "@ {"],
        close: "}",
        noise: &[
            "color: red;",
            "// .ghost {",
            "@include m(1);",
            "@if $a > 0 {\n}",
            "b: url(#{f(\"}\")});",
            "font: { size: 1px }",
            "margin: 0 { top: 1px }",
        ],
    },
    Language {
        name: "Less",
        head: "",
        open: ["@ {", "@ {"],
        close: "}",
        noise: &[
            "color: red;",
            "// .ghost {",
            ".m({ a: b });",
            "each(@c, { d: e });",
            "@{f}: g;",
            ".n(1; 2);",
        ],
    },
    Language {
        name: "Lua",
        head: "",
        open: ["function @()", "local @ = function()"],
        close: "end",
        noise: &[
            "local v = 1",
            "--[[\nfunction ghost()\n]]",
            "local s = \"function ghost()\"",
            "f(function() end)",
        ],
    },
    Language {
        name: "Ruby",
        head: "",
        open: ["module @", "def @"],
        close: "end",
        noise: &["v = 1", "# def ghost", "s = \"def ghost\"", "xs.each do |x|\nend"],
    },
];

/// 宣言と、その中の宣言。
#[derive(Clone, Debug)]
struct Node(Vec<Node>);

fn forests() -> impl Strategy<Value = Vec<Node>> {
    let leaf = Just(Node(Vec::new()));
    let node = leaf.prop_recursive(4, 12, 3, |inner| prop::collection::vec(inner, 0..3).prop_map(Node));
    prop::collection::vec(node, 1..4)
}

struct Writer<'a> {
    language: &'a Language,
    /// はさむ行の番号。繰り返し使う。
    noises: &'a [prop::sample::Index],
    used: usize,
    source: String,
    wanted: Vec<(usize, String)>,
}

impl Writer<'_> {
    fn line(&mut self, depth: usize, line: &str) {
        self.source += &format!("{}{line}\n", "  ".repeat(depth));
    }

    fn noise(&mut self, depth: usize) {
        let at = self.noises[self.used % self.noises.len()].index(self.language.noise.len());
        self.used += 1;
        self.line(depth, self.language.noise[at]);
    }

    fn node(&mut self, node: &Node, depth: usize) {
        let name = format!("D{}", self.wanted.len());
        self.noise(depth);
        self.line(depth, &self.language.open[depth.min(1)].replace('@', &name));
        self.wanted.push((depth, name));
        node.0.iter().for_each(|child| self.node(child, depth + 1));
        self.noise(depth + 1);
        self.line(depth, self.language.close);
    }
}

proptest! {
    #[test]
    fn a_written_tree_is_read_back(
        forest in forests(),
        noises in prop::collection::vec(any::<prop::sample::Index>(), 1..8),
    ) {
        for language in LANGUAGES {
            let mut writer = Writer { language, noises: &noises, used: 0, source: language.head.into(), wanted: Vec::new() };
            forest.iter().for_each(|node| writer.node(node, 0));
            let found: Vec<_> = outline(language.name, &writer.source).into_iter().map(|s| (s.depth, s.name)).collect();
            prop_assert_eq!(found, writer.wanted, "{}:\n{}", language.name, writer.source);
        }
    }
}
