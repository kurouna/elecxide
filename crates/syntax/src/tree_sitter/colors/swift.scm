(line_comment) @comment
(self) @variable.builtin
(attribute) @attribute
(directive) @keyword.directive
(definition name: _ @function)
((member name: (name) @keyword) (#any-of? @keyword "init" "self"))
