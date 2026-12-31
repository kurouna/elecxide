;; 注釈
(defun add (a b)
  "説明"
  (if a (format t "日本" 10) nil))
(defmacro when-x (x) `(when ,x :key))
(defvar *limit* 10)
