(comment) @comment
(block_comment) @comment
(str_lit) @string
(char_lit) @string
(num_lit) @number
(complex_num_lit) @number
(kwd_lit) @constant
(nil_lit) @constant
["(" ")"] @punctuation

(list_lit . (sym_lit) @function)
((sym_lit) @constant (#match? @constant "^([+*].*[+*]|t)$"))
((list_lit . (sym_lit) @keyword)
 (#match? @keyword "^(?i:and|assert|block|case|catch|ccase|cond|declaim|declare|defclass|defconstant|define-condition|defpackage|defparameter|defstruct|deftype|defvar|destructuring-bind|dolist|dotimes|ecase|eval-when|flet|go|handler-bind|handler-case|if|in-package|labels|let|let[*]|locally|loop|macrolet|multiple-value-bind|or|prog1|prog2|progn|quote|return|return-from|setf|setq|tagbody|the|throw|typecase|unless|unwind-protect|when|with-accessors|with-open-file|with-slots)$"))

(defun_keyword) @keyword
(defun_header function_name: (_) @function)
(loop_macro "loop" @keyword)
(for_clause_word) @keyword
(accumulation_verb) @keyword
(defun_header lambda_list: (list_lit (sym_lit) @variable))
