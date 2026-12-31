; 元の定義は正規表現の誤記で当たらず、大文字だけの名前が型の色になる。
((identifier) @constant (#match? @constant "^[A-Z][A-Z0-9_]+$"))

; 元の定義では、数が定数の色になる。
[(integer_literal) (float_literal)] @number
