//! 字句だけを読む、自作の小さな文法。公の文法の表が大きすぎる言語と、使える文法の無い言語のためのもの。
//!
//! 構文の木は作らないので、見出しは求められない。文法は `languages`、そこから作った C は `parsers`。

use tree_sitter_language::LanguageFn;

macro_rules! languages {
    ($($name:ident = $function:ident;)*) => {
        unsafe extern "C" {
            $(fn $function() -> *const ();)*
        }
        $(
            // SAFETY: `tree-sitter generate` の作った関数で、変わらない表へのポインタを返すだけ
            pub const $name: LanguageFn = unsafe { LanguageFn::from_raw($function) };
        )*
        /// すべての文法。
        pub const ALL: &[(&str, LanguageFn)] = &[$((stringify!($name), $name)),*];
    };
}

languages! {
    APACHE = tree_sitter_flat_apache;
    COFFEESCRIPT = tree_sitter_flat_coffeescript;
    CRYSTAL = tree_sitter_flat_crystal;
    FSHARP = tree_sitter_flat_fsharp;
    NIM = tree_sitter_flat_nim;
    OCAML = tree_sitter_flat_ocaml;
    SASS = tree_sitter_flat_sass;
    SWIFT = tree_sitter_flat_swift;
    VERILOG = tree_sitter_flat_verilog;
}
