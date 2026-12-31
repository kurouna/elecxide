; 文の中は asciidoc_inline.scm が受け持つ。

(document_title [(title_h0_marker) (line)] @markup.heading)
[(title1) (title2) (title3) (title4) (title5)] @markup.heading
(block_title) @markup.strong

[(line_comment) (block_comment)] @comment

[
  (list_marker_star)
  (list_marker_hyphen)
  (list_marker_dot)
  (list_marker_digit)
  (list_marker_geek)
  (list_marker_alpha)
  (checked_list_marker_checked)
  (checked_list_marker_unchecked)
  (callout_list_marker)
  (description_marker)
] @markup.list
(description_list_item (term) @markup.strong)

(document_attr (attr_name) @property)
(document_attr (line) @string)
[(document_attr_marker) (element_attr_marker)] @punctuation
(element_attr (attr_value) @attribute)
(block_macro (block_macro_name) @keyword)
(block_macro (target) @markup.link)

[(listing_block_body) (literal_block_body) (ident_block)] @markup.raw
[
  (listing_block_start_marker)
  (listing_block_end_marker)
  (literal_block_marker)
  (passthrough_block_marker)
  (delimited_block_start_marker)
  (delimited_block_end_marker)
  (quoted_block_start_marker)
  (quoted_block_end_marker)
  (sidebar_block_start_marker)
  (sidebar_block_end_marker)
  (open_block_marker)
  (table_block_marker)
  (csv_table_block_marker)
  (dsv_table_block_marker)
  (ntable_block_marker)
  (breaks)
  (hard_wrap)
  (list_continuation)
] @punctuation
(table_cell "|" @punctuation)
