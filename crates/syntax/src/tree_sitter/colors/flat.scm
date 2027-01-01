; 字句だけの文法 (crates/grammars) に共通の色。
;
; 親の無い並び (`"." . (name)` など) は書かない。平らな木では、色を求める範囲の外まで、本文全体をたどってしまう。
(keyword) @keyword
(constant) @constant.builtin
(identifier) @variable
(number) @number
(operator) @operator
(block_comment) @comment
[(string_start) (string_text) (string_end) (regex)] @string
(escape) @string.escape
[(interpolation_start) (interpolation_end)] @punctuation.special
["(" ")" "[" "]" "{" "}"] @punctuation.bracket
["," ";" ":" "." "\\"] @punctuation.delimiter
