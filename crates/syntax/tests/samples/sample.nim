## 図形
import std/strformat
#[ 外 #[ 内 ]# 続き ]#
type
  Circle* = object of RootObj
    radius*: float

proc area*(c: Circle): float {.inline.} =
  result = 3.14 * c.radius

iterator count(n: int): int =
  for i in 0..<n:
    yield i

when isMainModule:
  let c = Circle(radius: 2.0)
  echo fmt"日本 {c.area()} と {{そのまま}}", 'x', 10'u8
  echo "改行\n", r"C:\dir\", """生 "の" 文字"""
  discard nil
