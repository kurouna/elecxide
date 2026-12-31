;; A small plugin for elecxide. Run it with  M-x hello-world
;;
;; This file is written only when the plugins folder is made, so feel free to edit or delete it.
;; After a change, M-x reload-plugins reads it again. docs/PLUGINS.md describes every function here.
(module
  (memory (export "memory") 1)

  ;; What the plugin is. \22 is a double quote and \5c is a backslash.
  (data (i32.const 0) "{\22name\22:\22Hello\22,\22version\22:\221.0\22,\22commands\22:[{\22name\22:\22hello-world\22,\22description\22:\22Insert \5c\22Hello, World!\5c\22 at the cursor\22}]}")

  ;; What to do: an edit without a place replaces the selection, or goes in at the cursor.
  (data (i32.const 256) "{\22edits\22:[{\22text\22:\22Hello, World!\22}],\22message\22:\22Hello, World!\22}")

  ;; The version of the rules this file follows.
  (func (export "abi") (result i32)
    (i32.const 1))

  ;; Where the editor may write its input. This plugin does not read it.
  (global $free (mut i32) (i32.const 1024))
  (func (export "alloc") (param $len i32) (result i32)
    (local $at i32)
    (local.set $at (global.get $free))
    (global.set $free (i32.add (global.get $free) (local.get $len)))
    ;; Make the memory large enough. One page is 65536 bytes.
    (if (i32.gt_u (global.get $free) (i32.mul (memory.size) (i32.const 65536)))
      (then (drop (memory.grow (i32.add (i32.shr_u (local.get $len) (i32.const 16)) (i32.const 1))))))
    (local.get $at))

  ;; An answer is a place and a length: (place << 32) | length.
  (func $answer (param $at i32) (param $len i32) (result i64)
    (i64.or
      (i64.shl (i64.extend_i32_u (local.get $at)) (i64.const 32))
      (i64.extend_i32_u (local.get $len))))

  (func (export "describe") (result i64)
    (call $answer (i32.const 0) (i32.const 123)))

  (func (export "run") (param $at i32) (param $len i32) (result i64)
    (call $answer (i32.const 256) (i32.const 62))))
