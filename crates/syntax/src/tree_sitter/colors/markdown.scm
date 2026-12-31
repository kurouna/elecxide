; 文の中は markdown_inline.scm が受け持つ。

(atx_heading) @markup.heading
(setext_heading) @markup.heading

[
  (list_marker_plus)
  (list_marker_minus)
  (list_marker_star)
  (list_marker_dot)
  (list_marker_parenthesis)
  (task_list_marker_checked)
  (task_list_marker_unchecked)
] @markup.list

(thematic_break) @punctuation
(block_quote_marker) @punctuation
(block_quote (block_continuation) @punctuation)
(block_quote (paragraph (block_continuation) @punctuation))
(block_quote (paragraph (inline (block_continuation) @punctuation)))

(indented_code_block) @markup.raw
(code_fence_content) @markup.raw
(fenced_code_block_delimiter) @punctuation
(info_string) @label

(link_reference_definition (link_label) @label)
(link_destination) @markup.link
(link_title) @string
(html_block) @tag
(pipe_table_header (pipe_table_cell) @markup.strong)
(pipe_table_delimiter_row) @punctuation
["|"] @punctuation
[(minus_metadata) (plus_metadata)] @comment
