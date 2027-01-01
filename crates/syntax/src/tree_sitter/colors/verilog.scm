(line_comment) @comment
(builtin_type) @type
(builtin_function) @function
(attribute) @attribute
(directive) @keyword.directive
(definition name: _ @type)
((definition _ @keyword name: _ @function) (#eq? @keyword "task"))
; つなぐ端子 `.clk(clk)`
(member name: (name) @property)
