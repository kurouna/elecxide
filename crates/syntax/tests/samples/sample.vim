" 注釈
set number tabstop=4
let g:limit = 10
function! s:Add(a, b) abort
  return a:a + a:b
endfunction
function app#show() abort
  if has('nvim') && g:limit > 1.5
    echo "日本"
  endif
endfunction
nnoremap <leader>w :w<CR>
augroup app
  autocmd!
  autocmd BufRead *.md set wrap
augroup END
command! Show call app#show()
