module Shapes
// 図形
(* 外 (* 内 *) 続き *)
[<Struct>]
type Circle = { Radius: float }

let area (c: Circle) : float = System.Math.PI * c.Radius ** 2.0
let show name count =
    let first = 'a'
    printfn $"日本 {name.ToUpper()} と {{そのまま}} {count + 1}\n"
    let path = @"C:\dir\""x"""
    match count with
    | 0 -> None
    | n when n > 1 -> Some(n)
    | _ -> failwith """生 "の" 文字"""
let product = List.reduce (*) [1..3]
