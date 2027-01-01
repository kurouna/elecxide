(* 図形 (* 内 *) 続き *)
open Printf
module Shape = struct
  type t = { radius : float; name : string } [@@deriving show]
  let area ?(scale = 1.0) ~unit:u c = scale *. c.radius ** 2.
end
let rec length : 'a list -> int = function
  | [] -> 0
  | _ :: rest -> 1 + length rest
let () = printf "日本 %d\n" (length ['a'; '\n'])
let raw = {id|そのまま "x" |} まだ|id}
let found = List.exists (fun x -> x = true) []
