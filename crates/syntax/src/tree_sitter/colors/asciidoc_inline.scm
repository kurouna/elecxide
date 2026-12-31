(emphasis) @markup.strong
(ltalic) @markup.italic
[(monospace) (passthrough)] @markup.raw
[(link_url) (email) (uri_label)] @markup.link
(xref (id) @markup.link)
(xref (reftext) @markup.link)
[(macro_name)] @keyword
(inline_macro (target) @markup.link)
(attribute_reference (attribute_name) @constant)
[(replacement) (escaped_sequence)] @string.escape
