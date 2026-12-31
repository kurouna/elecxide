# 注釈
greeting="日本"
add() { return 0; }
function find {
  if [ -n "$greeting" ]; then echo $greeting | grep x; fi
}
