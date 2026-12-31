(emphasis) @markup.italic
(strong_emphasis) @markup.strong
(strikethrough) @markup.strikethrough
(code_span) @markup.raw
[(emphasis_delimiter) (code_span_delimiter)] @punctuation

[(link_text) (image_description) (link_destination) (uri_autolink) (email_autolink)] @markup.link
(link_label) @label
(link_title) @string
(html_tag) @tag
[(entity_reference) (numeric_character_reference) (backslash_escape)] @escape
