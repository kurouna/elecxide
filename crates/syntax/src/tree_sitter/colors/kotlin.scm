; tree-sitter-kotlin-ng には、色の問い合わせが付いていない。

(identifier) @variable

[(line_comment) (block_comment) (shebang)] @comment
[(string_literal) (multiline_string_literal) (character_literal)] @string
(escape_sequence) @escape
(interpolation (_) @variable)
[(number_literal) (float_literal)] @number

((identifier) @keyword (#match? @keyword "^(break|continue)$"))
((identifier) @constant (#match? @constant "^([A-Z][A-Z0-9_]+|true|false|null)$"))

(user_type (identifier) @type)
(class_declaration name: (_) @type)
(object_declaration name: (_) @type)
(type_alias type: (identifier) @type)
(type_parameter (identifier) @type)
(package_header (qualified_identifier (identifier) @namespace))
(import (qualified_identifier (identifier) @namespace))
(annotation) @attribute
(label) @label
(enum_entry (identifier) @constant)

(function_declaration name: (_) @function)
(call_expression . (identifier) @function)
(call_expression . (navigation_expression (identifier) @function .))
(callable_reference (identifier) @function .)

[(this_expression) (super_expression)] @variable.builtin
[(class_modifier) (function_modifier) (inheritance_modifier) (member_modifier) (parameter_modifier)
 (platform_modifier) (property_modifier) (visibility_modifier) (variance_modifier) (reification_modifier)] @keyword

[
  "as" "as?" "by" "catch" "class" "companion" "constructor" "do" "else" "finally" "for" "fun"
  "get" "if" "import" "in" "!in" "init" "interface" "is" "!is" "object" "package" "return" "return@" "set" "throw"
  "try" "typealias" "val" "var" "when" "where" "while"
] @keyword

[
  "!" "!=" "!==" "!!" "%" "%=" "&&" "*" "*=" "+" "++" "+=" "-" "--" "-=" "->" ".." "..<" "/" "/=" "<" "<=" "="
  "==" "===" ">" ">=" "?:" "||"
] @operator

["(" ")" "[" "]" "{" "}" "," "." "?." ":" "::" ";"] @punctuation
