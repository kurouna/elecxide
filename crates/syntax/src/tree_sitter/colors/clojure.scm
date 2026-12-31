; 文法に付いてくる定義は値だけなので、呼ぶ名前と宣言を足す。

(list_lit . (sym_lit) @function)
((list_lit . (sym_lit) @keyword)
  (#any-of? @keyword
    "." ".." "->" "->>" "and" "as->" "binding" "case" "catch" "comment" "cond" "cond->" "cond->>" "condp" "declare"
    "def" "definterface" "defmacro" "defmethod" "defmulti" "defn" "defn-" "defonce" "defprotocol" "defrecord"
    "defstruct" "deftype" "do" "doall" "dorun" "doseq" "dosync" "dotimes" "doto" "extend" "extend-protocol"
    "extend-type" "finally" "fn" "fn*" "for" "future" "if" "if-let" "if-not" "if-some" "import" "lazy-seq" "let"
    "letfn" "locking" "loop" "monitor-enter" "monitor-exit" "new" "ns" "or" "proxy" "quote" "recur" "refer"
    "reify" "require" "set!" "some->" "some->>" "throw" "try" "use" "var" "when" "when-first" "when-let" "when-not"
    "when-some" "while" "with-open"))
((list_lit . (sym_lit) @_define . (sym_lit name: (_) @function))
  (#any-of? @_define "defn" "defn-" "defmacro" "defmulti" "defmethod"))
((list_lit . (sym_lit) @_define . (sym_lit name: (_) @type))
  (#any-of? @_define "definterface" "defprotocol" "defrecord" "defstruct" "deftype" "ns"))
((list_lit . (sym_lit) @_define . (sym_lit name: (_) @variable))
  (#any-of? @_define "def" "defonce"))

(regex_lit) @string
(dis_expr) @comment
["(" ")" "[" "]" "{" "}"] @punctuation
