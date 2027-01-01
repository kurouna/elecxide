//! 宣言のある言語の、見出しになる節。

pub const RUST: &str = r#"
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

/// 値が関数やクラスやオブジェクトの変数も、宣言と同じに扱う。オブジェクトと、`memo(() => …)` のように呼び出しで
/// 包んだ関数は、外側に書いたものだけ。
pub const JAVASCRIPT: &str = r#"
(generator_function_declaration name: (_) @name) @fn
(class_declaration name: (_) @name) @class
(method_definition name: (_) @name) @fn
(variable_declarator name: (identifier) @name value: [(arrow_function) (function_expression) (generator_function)]) @fn
(variable_declarator name: (identifier) @name value: (class)) @class
(program (_ (variable_declarator name: (identifier) @name
  value: (call_expression arguments: (arguments [(arrow_function) (function_expression)]))) @fn))
(program (export_statement (_ (variable_declarator name: (identifier) @name
  value: (call_expression arguments: (arguments [(arrow_function) (function_expression)]))) @fn)))
(program (_ (variable_declarator name: (identifier) @name value: (object)) @const))
(program (export_statement (_ (variable_declarator name: (identifier) @name value: (object)) @const)))
"#;

/// `JAVASCRIPT` に足す。
pub const JAVASCRIPT_ONLY: &str = r#"
(function_declaration name: (_) @name) @fn
(field_definition property: (_) @name value: [(arrow_function) (function_expression)]) @fn
"#;

/// `JAVASCRIPT` に足す。引数の型ごとに並べた宣言は、中身のあるものと合わせて 1 つにする。
pub const TYPESCRIPT: &str = r#"
((function_signature name: (_) @name) @fn (#set! clause))
((function_declaration name: (_) @name) @fn (#set! clause))
(abstract_method_signature name: (_) @name) @fn
(ambient_declaration (class_declaration body: (class_body (method_signature name: (_) @name) @fn (#set! clause))))
(ambient_declaration (abstract_class_declaration body: (class_body (method_signature name: (_) @name) @fn (#set! clause))))
(ambient_declaration (_ body: (statement_block (class_declaration body: (class_body (method_signature name: (_) @name) @fn (#set! clause))))))
(ambient_declaration (_ body: (statement_block (export_statement (class_declaration body: (class_body (method_signature name: (_) @name) @fn (#set! clause)))))))
(program (_ (variable_declarator
  name: (identifier) @name value: [(as_expression . (object)) (satisfies_expression . [(object) (as_expression . (object))])]) @const))
(program (export_statement (_ (variable_declarator
  name: (identifier) @name value: [(as_expression . (object)) (satisfies_expression . [(object) (as_expression . (object))])]) @const)))
(abstract_class_declaration name: (_) @name) @class
(interface_declaration name: (_) @name) @interface
(type_alias_declaration name: (_) @name) @type
(enum_declaration name: (_) @name) @enum
(internal_module name: (_) @name) @mod
(module name: (_) @name) @mod
(public_field_definition name: (_) @name value: [(arrow_function) (function_expression)]) @fn
"#;

pub const PYTHON: &str = r#"
(function_definition name: (_) @name) @fn
(class_definition name: (_) @name) @class
"#;

/// 名前は宣言の奥にある。ポインターを返すなら、もう 1 段深い。
pub const C: &str = r#"
(function_definition declarator: (function_declarator declarator: (_) @name)) @fn
(function_definition declarator: (pointer_declarator declarator: (function_declarator declarator: (_) @name))) @fn
(function_definition declarator: (pointer_declarator declarator: (pointer_declarator declarator: (function_declarator declarator: (_) @name)))) @fn
(struct_specifier name: (_) @name body: (_)) @struct
(union_specifier name: (_) @name body: (_)) @union
(enum_specifier name: (_) @name body: (_)) @enum
(type_definition declarator: (type_identifier) @name) @type
(preproc_function_def name: (_) @name) @macro
"#;

/// `C` に足す。クラスの中の宣言は、名前を大文字と `_` だけで書いたマクロ (`Q_DISABLE_COPY(A);`) を除く。
pub const CPP: &str = r#"
(function_definition declarator: (reference_declarator (function_declarator declarator: (_) @name))) @fn
(function_definition declarator: (operator_cast) @name) @fn
(field_declaration declarator: (function_declarator declarator: [(field_identifier) (operator_name)] @name)) @fn
(field_declaration declarator: (pointer_declarator declarator: (function_declarator declarator: [(field_identifier) (operator_name)] @name))) @fn
(field_declaration declarator: (reference_declarator (function_declarator declarator: [(field_identifier) (operator_name)] @name))) @fn
((field_declaration_list (declaration declarator: (function_declarator declarator: (_) @name)) @fn) (#not-match? @name "^[A-Z0-9]+_[A-Z0-9_]+$"))
((field_declaration_list (declaration declarator: (operator_cast) @name) @fn) (#not-match? @name "^[A-Z0-9]+_[A-Z0-9_]+$"))
((field_declaration_list (template_declaration (declaration declarator: (function_declarator declarator: (_) @name)) @fn)) (#not-match? @name "^[A-Z0-9]+_[A-Z0-9_]+$"))
((field_declaration_list (preproc_ifdef (declaration declarator: (function_declarator declarator: (_) @name)) @fn)) (#not-match? @name "^[A-Z0-9]+_[A-Z0-9_]+$"))
((field_declaration_list (preproc_ifdef (declaration declarator: (operator_cast) @name) @fn)) (#not-match? @name "^[A-Z0-9]+_[A-Z0-9_]+$"))
((field_declaration_list (preproc_ifdef (template_declaration (declaration declarator: (function_declarator declarator: (_) @name)) @fn))) (#not-match? @name "^[A-Z0-9]+_[A-Z0-9_]+$"))
((field_declaration_list (preproc_if (declaration declarator: (function_declarator declarator: (_) @name)) @fn)) (#not-match? @name "^[A-Z0-9]+_[A-Z0-9_]+$"))
((field_declaration_list (preproc_if (declaration declarator: (operator_cast) @name) @fn)) (#not-match? @name "^[A-Z0-9]+_[A-Z0-9_]+$"))
((field_declaration_list (preproc_if (template_declaration (declaration declarator: (function_declarator declarator: (_) @name)) @fn))) (#not-match? @name "^[A-Z0-9]+_[A-Z0-9_]+$"))
(class_specifier name: (_) @name body: (_)) @class
(namespace_definition name: (_) @name) @mod
(alias_declaration name: (_) @name) @type
"#;

/// `C` に足す。
pub const OBJECTIVE_C: &str = r#"
(class_interface . (identifier) @name) @interface
(class_implementation . (identifier) @name) @impl
(protocol_declaration . (identifier) @name) @interface
(method_definition (method_type) . (identifier) @name) @fn
(method_declaration (method_type) . (identifier) @name) @fn
"#;

pub const CSHARP: &str = r#"
(namespace_declaration name: (_) @name) @mod
(file_scoped_namespace_declaration name: (_) @name) @mod
(delegate_declaration name: (_) @name) @type
(interface_declaration name: (_) @name) @interface
(class_declaration name: (_) @name) @class
(struct_declaration name: (_) @name) @struct
(record_declaration name: (_) @name) @class
(enum_declaration name: (_) @name) @enum
(constructor_declaration name: (_) @name) @fn
(destructor_declaration name: (_) @name) @fn
(method_declaration name: (_) @name) @fn
(property_declaration name: (_) @name) @property
"#;

pub const JAVA: &str = r#"
(interface_declaration name: (_) @name) @interface
(annotation_type_declaration name: (_) @name) @interface
(class_declaration name: (_) @name) @class
(record_declaration name: (_) @name) @class
(enum_declaration name: (_) @name) @enum
(constructor_declaration name: (_) @name) @fn
(compact_constructor_declaration name: (_) @name) @fn
(method_declaration name: (_) @name) @fn
"#;

pub const GO: &str = r#"
(function_declaration name: (_) @name) @fn
(method_declaration name: (_) @name) @fn
(type_spec name: (_) @name type: (struct_type)) @struct
(type_spec name: (_) @name type: (interface_type)) @interface
(type_spec name: (_) @name type: [(type_identifier) (qualified_type) (function_type) (map_type) (slice_type) (array_type) (pointer_type) (channel_type)]) @type
(type_alias name: (_) @name) @type
(source_file (const_declaration (const_spec name: (_) @name) @const))
"#;

pub const KOTLIN: &str = r#"
(class_declaration "class" name: (_) @name) @class
(class_declaration "interface" name: (_) @name) @interface
(object_declaration name: (_) @name) @object
(companion_object name: (_) @name) @object
(companion_object !name "companion" @name) @object
(secondary_constructor "constructor" @name) @fn
(function_declaration name: (_) @name) @fn
(type_alias type: (identifier) @name) @type
"#;

/// 本体は、名前のある節の外にある。
pub const DART: &str = r#"
(class_declaration name: (_) @name) @class
(mixin_declaration name: (_) @name) @trait
(enum_declaration name: (_) @name) @enum
(extension_declaration name: (_) @name) @impl
(extension_type_declaration name: (_) @name) @type
(type_alias . (type_identifier) @name) @type
((function_signature name: (_) @name) @fn (#set! body "function_body"))
((getter_signature name: (_) @name) @fn (#set! body "function_body"))
((setter_signature name: (_) @name) @fn (#set! body "function_body"))
((constructor_signature name: (_) @name . parameters: (_)) @fn (#set! body "function_body"))
((constant_constructor_signature name: (_) @name . parameters: (_)) @fn (#set! body "function_body"))
((factory_constructor_signature name: (_) @name . parameters: (_)) @fn (#set! body "function_body"))
((redirecting_factory_constructor_signature name: (_) @name . parameters: (_)) @fn (#set! body "function_body"))
"#;

pub const PHP: &str = r#"
(namespace_definition name: (_) @name) @mod
(interface_declaration name: (_) @name) @interface
(class_declaration name: (_) @name) @class
(trait_declaration name: (_) @name) @trait
(enum_declaration name: (_) @name) @enum
(method_declaration name: (_) @name) @fn
(function_definition name: (_) @name) @fn
"#;

pub const PROTO: &str = r#"
(message (message_name) @name) @struct
(enum (enum_name) @name) @enum
(service (service_name) @name) @service
(rpc (rpc_name) @name) @fn
"#;

pub const RUBY: &str = r#"
(module name: (_) @name) @mod
(class name: (_) @name) @class
(method name: (_) @name) @fn
(singleton_method name: (_) @name) @fn
"#;

pub const LUA: &str = r#"
(function_declaration name: (_) @name) @fn
(assignment_statement (variable_list . name: (_) @name .) (expression_list . value: (function_definition) .)) @fn
(field name: (identifier) @name value: (function_definition)) @fn
"#;

pub const SHELL: &str = r#"
(function_definition name: (_) @name) @fn
"#;

pub const POWERSHELL: &str = r#"
(function_statement (function_name) @name) @fn
(class_statement . (simple_name) @name) @class
(class_method_definition (simple_name) @name) @fn
(enum_statement . (simple_name) @name) @enum
"#;

pub const SQL: &str = r#"
(create_table (object_reference) @name) @table
(create_view (object_reference) @name) @view
(create_function (object_reference) @name) @fn
(create_materialized_view (object_reference) @name) @view
(create_type (object_reference) @name) @type
(create_procedure (object_reference) @name) @fn
(create_trigger . (keyword_create) (keyword_trigger) . (object_reference) @name) @fn
"#;

pub const EMACS_LISP: &str = r#"
(function_definition name: (_) @name) @fn
(macro_definition name: (_) @name) @macro
(special_form ["defvar" "defconst"] . (symbol) @name) @const
"#;

/// `defun` のほか、`defmacro` なども同じ節になる。
pub const LISP: &str = r#"
(defun (defun_header function_name: (_) @name)) @fn
"#;

pub const GRAPHQL: &str = r#"
(object_type_definition (name) @name) @type
(interface_type_definition (name) @name) @interface
(input_object_type_definition (name) @name) @struct
(enum_type_definition (name) @name) @enum
(union_type_definition (name) @name) @union
(scalar_type_definition (name) @name) @type
(operation_definition (name) @name) @fn
(fragment_definition (fragment_name) @name) @fn
"#;

/// 関数は型の行だけ。式の方は、場合ごとに何度も現れる。
pub const HASKELL: &str = r#"
(data_type name: (_) @name) @type
(newtype name: (_) @name) @type
(class name: (_) @name) @class
(signature name: (_) @name) @fn
(type_synonym name: (_) @name) @type
(instance name: (_) @name patterns: (_) @name) @impl
"#;

pub const JULIA: &str = r#"
(module_definition name: (_) @name) @mod
(struct_definition (type_head) @name) @struct
(function_definition (signature (call_expression . (_) @name))) @fn
(macro_definition (signature (call_expression . (_) @name))) @macro
(assignment . (call_expression . (_) @name)) @fn
(assignment . (where_expression . (call_expression . (_) @name))) @fn
"#;

pub const R: &str = r#"
(binary_operator lhs: (identifier) @name rhs: (function_definition)) @fn
"#;

pub const SCALA: &str = r#"
(trait_definition name: (_) @name) @trait
(class_definition name: (_) @name) @class
(object_definition name: (_) @name) @object
(enum_definition name: (_) @name) @enum
(function_definition name: (_) @name) @fn
(function_declaration name: (_) @name) @fn
"#;

pub const VHDL: &str = r#"
(entity_declaration entity: (_) @name) @entity
(architecture_definition architecture: (_) @name) @impl
(package_declaration package: (_) @name) @mod
(package_definition package: (_) @name) @impl
"#;

pub const CMAKE: &str = r#"
(function_def (function_command (argument_list . (argument) @name))) @fn
(macro_def (macro_command (argument_list . (argument) @name))) @macro
"#;

pub const PERL: &str = r#"
(package_statement name: (_) @name) @mod
(class_statement name: (_) @name) @class
(role_statement name: (_) @name) @trait
(subroutine_declaration_statement name: (_) @name) @fn
(method_declaration_statement name: (_) @name) @fn
"#;

pub const GROOVY: &str = r#"
(class_declaration name: (_) @name) @class
(interface_declaration name: (_) @name) @interface
(trait_declaration name: (_) @name) @trait
(enum_declaration name: (_) @name) @enum
(record_declaration name: (_) @name) @struct
(annotation_type_declaration name: (_) @name) @interface
(constructor_declaration name: (_) @name) @fn
(compact_constructor_declaration name: (_) @name) @fn
(method_declaration name: (_) @name) @fn
"#;

pub const VIM: &str = r#"
(function_definition (function_declaration name: (_) @name)) @fn
"#;

/// 宣言も、ただの呼び出しの形をしている。
pub const ELIXIR: &str = r#"
((call target: (identifier) @_word (arguments . (_) @name)) @mod (#eq? @_word "defmodule"))
((call target: (identifier) @_word (arguments . (_) @name)) @trait (#eq? @_word "defprotocol"))
((call target: (identifier) @_word (arguments . (_) @name)) @impl (#eq? @_word "defimpl"))
((call target: (identifier) @_word (arguments . [
    (identifier) @name
    (call target: (identifier) @name)
    (binary_operator left: (identifier) @name operator: "when")
    (binary_operator left: (call target: (identifier) @name) operator: "when")
  ])) @fn
  (#any-of? @_word "def" "defp" "defdelegate") (#set! clause))
((call target: (identifier) @_word (arguments . [
    (identifier) @name
    (call target: (identifier) @name)
    (binary_operator left: (call target: (identifier) @name) operator: "when")
  ])) @macro
  (#any-of? @_word "defmacro" "defmacrop" "defguard" "defguardp") (#set! clause))
"#;

pub const ERLANG: &str = r#"
(module_attribute name: (_) @name) @mod
(pp_define lhs: (macro_lhs name: (_) @name)) @macro
(record_decl name: (_) @name) @struct
(type_alias name: (type_name name: (_) @name)) @type
(opaque name: (type_name name: (_) @name)) @type
((fun_decl clause: (function_clause name: (_) @name)) @fn (#set! clause))
"#;

/// 宣言も、ただのリストの形をしている。
pub const CLOJURE: &str = r#"
((list_lit . (sym_lit) @_word . (sym_lit name: (_) @name)) @mod (#eq? @_word "ns"))
((list_lit . (sym_lit) @_word . (sym_lit name: (_) @name)) @const (#any-of? @_word "def" "defonce"))
((list_lit . (sym_lit) @_word . (sym_lit name: (_) @name)) @fn (#any-of? @_word "defn" "defn-" "defmulti"))
((list_lit . (sym_lit) @_word . (sym_lit name: (_) @name)) @macro (#eq? @_word "defmacro"))
((list_lit . (sym_lit) @_word . (sym_lit name: (_) @name)) @interface
  (#any-of? @_word "defprotocol" "definterface"))
((list_lit . (sym_lit) @_word . (sym_lit name: (_) @name)) @struct (#any-of? @_word "defrecord" "deftype"))
"#;
