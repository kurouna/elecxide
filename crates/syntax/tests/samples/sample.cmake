# 注釈
set(NAME "app")
function(add key)
  if(NAME)
    message(STATUS "${NAME}")
  endif()
endfunction()
