# 注釈
{ pkgs, ... }:
let name = "日本"; size = 10;
in {
  shell = if true then pkgs.mkShell { inherit name; } else null;
}
