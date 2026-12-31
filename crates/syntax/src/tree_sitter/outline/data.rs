//! 文書とデータの言語の、見出しになる節。

/// 大きいデータで見出しだらけにならないよう、いちばん上のものと、中身のあるものだけ。
pub const JSON: &str = r#"
(document (object (pair key: (string (string_content) @name)) @key))
(pair key: (string (string_content) @name) value: [(object) (array)]) @key
"#;

/// `JSON` と同じ決まり。
pub const YAML: &str = r#"
(document (block_node (block_mapping (block_mapping_pair key: (_) @name) @key)))
(block_mapping_pair key: (_) @name value: (block_node [(block_mapping) (block_sequence)])) @key
"#;

pub const TOML: &str = r#"
(table . (_) @name) @key
(table_array_element . (_) @name) @key
"#;

pub const CSS: &str = r#"
(rule_set (block) @until) @rule
(media_statement (block) @until) @rule
(supports_statement (block) @until) @rule
(keyframes_statement (keyframe_block_list) @until) @rule
(at_rule (block) @until) @rule
"#;

pub const HTML: &str = r#"
(element) @heading
"#;

pub const MAKEFILE: &str = r#"
(rule (targets) @name) @target
"#;

pub const DOCKERFILE: &str = r#"
(from_instruction as: (image_alias) @name) @stage
"#;

pub const BATCH: &str = r#"
((label) @name) @target
"#;

pub const DIFF: &str = r#"
(block (new_file (filename) @name)) @file
"#;
