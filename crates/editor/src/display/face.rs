/// 色の意味。実際の色は配色が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Face {
    // 本文
    Comment,
    String,
    Number,
    Keyword,
    Function,
    Type,
    Constant,
    Variable,
    Property,
    Operator,
    Punctuation,
    Tag,
    Attribute,
    Heading,
    // 編集の状態
    Region,
    Match,
    CurrentMatch,
    /// 飛び先のラベル。
    Label,
    Paren,
    ParenMismatch,
    CurrentLine,
    Preedit,
    PreeditTarget,
    // ミニバッファ
    Prompt,
    Selected,
}

impl Face {
    pub const ALL: [(Self, &'static str); 25] = [
        (Self::Comment, "comment"),
        (Self::String, "string"),
        (Self::Number, "number"),
        (Self::Keyword, "keyword"),
        (Self::Function, "function"),
        (Self::Type, "type"),
        (Self::Constant, "constant"),
        (Self::Variable, "variable"),
        (Self::Property, "property"),
        (Self::Operator, "operator"),
        (Self::Punctuation, "punctuation"),
        (Self::Tag, "tag"),
        (Self::Attribute, "attribute"),
        (Self::Heading, "heading"),
        (Self::Region, "region"),
        (Self::Match, "match"),
        (Self::CurrentMatch, "current-match"),
        (Self::Label, "label"),
        (Self::Paren, "paren"),
        (Self::ParenMismatch, "paren-mismatch"),
        (Self::CurrentLine, "current-line"),
        (Self::Preedit, "preedit"),
        (Self::PreeditTarget, "preedit-target"),
        (Self::Prompt, "prompt"),
        (Self::Selected, "selected"),
    ];
}
