//! キーを受け取る層の名前。割り当ては `input::keys` が持つ。

/// キーを受け取る層の名前。後から積んだものが先に受け取る。使う部品がそれぞれ定義する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer(pub &'static str);

impl Layer {
    pub const GLOBAL: Self = Self("global");
    pub(crate) const MINIBUFFER: Self = Self("minibuffer");
    pub(crate) const SEARCH: Self = Self("isearch");
    pub(crate) const REPLACE: Self = Self("query-replace");
    /// 問い合わせ置換を、ファイルをまたいで続けている間。
    pub(crate) const SWEEP: Self = Self("grep-query-replace");
    pub(crate) const JUMP: Self = Self("jump");
}
