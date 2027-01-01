//! 言語ごとの字句の違い。段の数え方はどの言語も同じで、違うのは「何を括弧として数えないか」だけ。

/// バッククォートの文字列。どちらも行をまたぐ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Backticks {
    None,
    /// `\` でエスケープする (JavaScript)。
    Escaped,
    /// 何もエスケープしない (Go)。
    Raw,
}

/// エスケープの効かない文字列の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RawStrings {
    None,
    /// `r"…"` `br#"…"#`
    Rust,
    /// `"""…"""` `@"…"`
    CSharp,
    /// `#"…"#` `"""…"""` `#"""…"""#`
    Swift,
    /// `R"delim(…)delim"`
    Cpp,
    /// `"""…"""` `'''…'''`
    Tripled {
        /// `'''` も使う。
        both: bool,
        /// `\` でエスケープする。
        escapes: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HashComments {
    None,
    All,
    /// 語の初めにあるときだけ。`${0##*/}` や `$#` や `a#b` は違う (シェル、YAML など)。
    AtWords,
    /// `$#` と `${#` は違う (PowerShell と Perl)。
    ExceptVariables,
    /// `#[` は属性の始まりで、コメントではない (PHP)。
    ExceptAttributes,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Dialect {
    /// `//` と `/* */` のコメント。
    pub(super) slash_comments: bool,
    pub(super) hash_comments: HashComments,
    /// ブロックコメントが入れ子になる。
    pub(super) nested_comments: bool,
    pub(super) backticks: Backticks,
    pub(super) raw_strings: RawStrings,
    /// `'` が文字だけでなくライフタイム `'a` にもなる。
    pub(super) lifetimes: bool,
    /// 数字のすぐ後の `'` は、文字列の始まりではなく桁区切り (C と C++ の `1'000`)。
    pub(super) digit_separators: bool,
    /// `/…/` の正規表現がある。
    pub(super) regex: bool,
    /// 引用符の無い `url(http://…)` がある。
    pub(super) bare_urls: bool,
}

impl Dialect {
    pub const C: Self = Self {
        slash_comments: true,
        hash_comments: HashComments::None,
        nested_comments: false,
        backticks: Backticks::None,
        raw_strings: RawStrings::None,
        lifetimes: false,
        // C のほかの言語にも、数字にすぐ文字列が続く書き方は無い
        digit_separators: true,
        regex: false,
        bare_urls: false,
    };
    pub const JAVASCRIPT: Self = Self { backticks: Backticks::Escaped, regex: true, ..Self::C };
    pub const GO: Self = Self { backticks: Backticks::Raw, ..Self::C };
    pub const CSS: Self = Self { bare_urls: true, ..Self::C };
    pub const RUST: Self =
        Self { nested_comments: true, raw_strings: RawStrings::Rust, lifetimes: true, ..Self::C };
    pub const CSHARP: Self = Self { raw_strings: RawStrings::CSharp, ..Self::C };
    pub const SWIFT: Self = Self { nested_comments: true, raw_strings: RawStrings::Swift, ..Self::C };
    pub const CPP: Self = Self { raw_strings: RawStrings::Cpp, ..Self::C };
    pub const JAVA: Self =
        Self { raw_strings: RawStrings::Tripled { both: false, escapes: true }, ..Self::C };
    /// Kotlin と Scala。
    pub const KOTLIN: Self =
        Self { raw_strings: RawStrings::Tripled { both: false, escapes: false }, ..Self::C };
    /// Groovy と Dart。
    pub const GROOVY: Self =
        Self { raw_strings: RawStrings::Tripled { both: true, escapes: true }, ..Self::C };
    pub const PHP: Self =
        Self { hash_comments: HashComments::ExceptAttributes, backticks: Backticks::Escaped, ..Self::C };
    /// `#` から行末までがコメントの言語 (Python、YAML、シェルなど)。
    pub const HASH: Self = Self {
        slash_comments: false,
        hash_comments: HashComments::All,
        // シェルの `1'a b'`
        digit_separators: false,
        ..Self::C
    };
    /// PowerShell と Perl。
    pub const PERL: Self = Self { hash_comments: HashComments::ExceptVariables, ..Self::HASH };
    pub const SHELL: Self = Self { hash_comments: HashComments::AtWords, ..Self::HASH };
}
