//! 言語ごとの、見出しになる節。全体を種類の名前で、名前になる所を `name` で受ける。

use std::ops::ControlFlow;

use constants::syntax::MATCH_LIMIT;
use style::Face;
use text::Text;
use tree_sitter::{Node, QueryCapture, QueryCursor, QueryCursorOptions, QueryCursorState, StreamingIterator};

use super::{Symbol, nested, shown_name};
use crate::Source;
use crate::grammar::Grammar;

const NAME: &str = "name";
/// 1 つの名前が 2 つの部分から成るとき (`impl A for B`)、その間に置く語。
const BETWEEN: &str = " for ";

pub(crate) fn outline(
    grammar: &Grammar,
    root: Node<'_>,
    text: &Text,
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<Symbol>> {
    let query = grammar.outline()?;
    let mut stop = |_: &QueryCursorState| {
        if cancelled() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    };
    let options = QueryCursorOptions::new().progress_callback(&mut stop);
    let mut cursor = QueryCursor::new();
    cursor.set_match_limit(MATCH_LIMIT);
    let mut matches = cursor.matches_with_options(query, root, Source(text), options);
    let mut symbols = Vec::new();
    while let Some(m) = matches.next() {
        let of = |index: u32| query.capture_names()[index as usize];
        let (names, items): (Vec<QueryCapture<'_>>, Vec<QueryCapture<'_>>) =
            m.captures().iter().partition(|c| of(c.index) == NAME);
        let Some(item) = items.first() else { continue };
        let Some((kind, face)) = KINDS.iter().find(|(kind, _)| *kind == of(item.index)) else { continue };
        let parts: Vec<_> = names.iter().map(|c| text.slice(c.node.byte_range())).collect();
        symbols.push(Symbol {
            name: shown_name(&parts.join(BETWEEN)),
            kind,
            face: *face,
            range: item.node.byte_range(),
            depth: 0,
        });
    }
    drop(matches);
    (!cancelled()).then(|| nested(symbols))
}

/// 種類と、名前の色。
pub(crate) const KINDS: &[(&str, Face)] = &[
    ("fn", Face::Function),
    ("macro", Face::Function),
    ("struct", Face::Type),
    ("enum", Face::Type),
    ("union", Face::Type),
    ("trait", Face::Type),
    ("impl", Face::Type),
    ("type", Face::Type),
    ("class", Face::Type),
    ("interface", Face::Type),
    ("mod", Face::Keyword),
    ("const", Face::Constant),
    ("key", Face::Property),
];

pub(crate) const RUST: &str = r#"
(function_item name: (_) @name) @fn
(function_signature_item name: (_) @name) @fn
(macro_definition name: (_) @name) @macro
(struct_item name: (_) @name) @struct
(enum_item name: (_) @name) @enum
(union_item name: (_) @name) @union
(trait_item name: (_) @name) @trait
(impl_item !trait type: (_) @name) @impl
(impl_item trait: (_) @name type: (_) @name) @impl
(type_item name: (_) @name) @type
(mod_item name: (_) @name body: (_)) @mod
(source_file (const_item name: (_) @name) @const)
(source_file (static_item name: (_) @name) @const)
"#;

pub(crate) const JAVASCRIPT: &str = r#"
(function_declaration name: (_) @name) @fn
(generator_function_declaration name: (_) @name) @fn
(class_declaration name: (_) @name) @class
(method_definition name: (_) @name) @fn
(variable_declarator name: (identifier) @name value: [(arrow_function) (function_expression)]) @fn
"#;

pub(crate) const JAVASCRIPT_FIELDS: &str = r#"
(field_definition property: (_) @name value: [(arrow_function) (function_expression)]) @fn
"#;

pub(crate) const TYPESCRIPT: &str = r#"
(abstract_class_declaration name: (_) @name) @class
(interface_declaration name: (_) @name) @interface
(type_alias_declaration name: (_) @name) @type
(enum_declaration name: (_) @name) @enum
(internal_module name: (_) @name) @mod
(module name: (_) @name) @mod
(public_field_definition name: (_) @name value: [(arrow_function) (function_expression)]) @fn
"#;

pub(crate) const PYTHON: &str = r#"
(function_definition name: (_) @name) @fn
(class_definition name: (_) @name) @class
"#;

/// 大きいデータで見出しだらけにならないよう、いちばん上のものと、中身のあるものだけ。
pub(crate) const JSON: &str = r#"
(document (object (pair key: (string (string_content) @name)) @key))
(pair key: (string (string_content) @name) value: [(object) (array)]) @key
"#;
