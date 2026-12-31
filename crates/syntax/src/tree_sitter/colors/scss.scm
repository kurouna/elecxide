; SCSS と Less。文法は CSS のものなので、読めない変数は誤りの節になる。

((ERROR) @variable (#match? @variable "^[$@][A-Za-z_-][A-Za-z0-9_-]*$"))
(ERROR (identifier) @property)
(js_comment) @comment
(at_rule (keyword_query) @function)
