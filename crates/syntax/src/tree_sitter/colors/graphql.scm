; tree-sitter-graphql は、色の問い合わせをパッケージに入れていない。

(comment) @comment
(description) @comment
(string_value) @string
[(int_value) (float_value)] @number
[(boolean_value) (null_value) (enum_value)] @constant

(field (name) @property)
(field_definition (name) @property)
(input_value_definition (name) @property)
(object_field (name) @property)
(argument (name) @property)
(alias (name) @property)
(variable) @variable

(named_type) @type
(object_type_definition (name) @type)
(interface_type_definition (name) @type)
(input_object_type_definition (name) @type)
(enum_type_definition (name) @type)
(union_type_definition (name) @type)
(scalar_type_definition (name) @type)
(operation_definition (name) @function)
(fragment_name) @function
(directive) @attribute
(directive_definition (name) @attribute)

(operation_type) @keyword
["directive" "enum" "extend" "fragment" "implements" "input" "interface" "on" "scalar" "schema" "type" "union"] @keyword
["{" "}" "(" ")" "[" "]" ":"] @punctuation
["!" "=" "|" "&" "..."] @operator
