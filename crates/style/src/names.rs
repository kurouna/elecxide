//! 色を付けるものの名前。配色のファイルに書く名前も、ここで決める。

/// 列挙と、その名前の表を 1 か所に書く。
macro_rules! named {
    ($(#[$meta:meta])* $enum:ident { $($(#[$doc:meta])* $variant:ident = $name:literal,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $enum { $($(#[$doc])* $variant,)* }

        impl $enum {
            pub const ALL: &[Self] = &[$(Self::$variant,)*];

            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $name,)* }
            }

            pub fn named(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.name() == name)
            }
        }
    };
}

named! {
    /// 文字の色の意味。
    Face {
        // 本文
        Comment = "comment",
        String = "string",
        Number = "number",
        Keyword = "keyword",
        Function = "function",
        Type = "type",
        Constant = "constant",
        Variable = "variable",
        Property = "property",
        Operator = "operator",
        Punctuation = "punctuation",
        Tag = "tag",
        Attribute = "attribute",
        Heading = "heading",
        // 書式のある文書
        Strong = "strong",
        Emphasis = "emphasis",
        Strike = "strike",
        /// 文の中のコード。
        Code = "code",
        /// コードのかたまりの地。
        CodeBlock = "code-block",
        /// 引用の縦の線と、区切りの線。
        Line = "line",
        Link = "link",
        ListMark = "list-mark",
        /// うまく見せられなかった理由。
        Notice = "notice",
        // 変更の種類
        Added = "added",
        Removed = "removed",
        Modified = "modified",
        /// 変わった行の地。
        AddedLine = "added-line",
        RemovedLine = "removed-line",
        ModifiedLine = "modified-line",
        /// 変わった行の中の、違う文字の地。
        ModifiedText = "modified-text",
        /// 相手にだけ行がある所の地。
        Filler = "filler",
        // 編集の状態
        Region = "region",
        Match = "match",
        CurrentMatch = "current-match",
        /// 飛び先のラベル。
        Label = "label",
        Paren = "paren",
        ParenMismatch = "paren-mismatch",
        CurrentLine = "current-line",
        Preedit = "preedit",
        PreeditTarget = "preedit-target",
        /// 本文にまだ無い、補完の続き。
        Suggestion = "suggestion",
        // ミニバッファ
        Prompt = "prompt",
        Selected = "selected",
    }
}

named! {
    /// 画面の部品の色。
    Part {
        Background = "background",
        Foreground = "foreground",
        Cursor = "cursor",
        LineNumber = "line-number",
        TitleBarBackground = "title-bar-background",
        TitleBarForeground = "title-bar-foreground",
        ModeLineBackground = "mode-line-background",
        ModeLineForeground = "mode-line-foreground",
        InactiveModeLineBackground = "inactive-mode-line-background",
        InactiveModeLineForeground = "inactive-mode-line-foreground",
        MinibufferBackground = "minibuffer-background",
        MinibufferForeground = "minibuffer-foreground",
        PopupBackground = "popup-background",
        PopupBorder = "popup-border",
        Scrollbar = "scrollbar",
    }
}
