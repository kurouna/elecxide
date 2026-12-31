;; 注釈
(defvar app-limit 10)
(defun app-add (a b)
  "説明"
  (if a (message "日本") nil))
(defmacro app-when (x) `(when ,x))
