[(line_comment) (block_comment) (comment)] @comment

(command_name) @function
(_ command: _ @keyword)
(generic_command command: (command_name) @function)
(new_command_definition declaration: (curly_group_command_name (command_name) @function))

(begin name: (curly_group_text (text) @type))
(end name: (curly_group_text (text) @type))

(part text: (curly_group) @markup.heading)
(chapter text: (curly_group) @markup.heading)
(section text: (curly_group) @markup.heading)
(subsection text: (curly_group) @markup.heading)
(subsubsection text: (curly_group) @markup.heading)
(paragraph text: (curly_group) @markup.heading)
(subparagraph text: (curly_group) @markup.heading)

((generic_command command: (command_name) @_command arg: (curly_group (text) @markup.strong))
  (#eq? @_command "\\textbf"))
((generic_command command: (command_name) @_command arg: (curly_group (text) @markup.italic))
  (#any-of? @_command "\\emph" "\\textit" "\\textsl"))
((generic_command command: (command_name) @_command arg: (curly_group (text) @markup.raw))
  (#eq? @_command "\\texttt"))

(path) @string
(uri) @markup.link
(label) @constant
(citation keys: (curly_group_text_list (text) @constant))
(key_value_pair key: (text) @attribute)
(placeholder) @variable
(source_code) @markup.raw
(operator) @operator

["{" "}" "[" "]" "$" "$$" "\\[" "\\]" "\\(" "\\)"] @punctuation
