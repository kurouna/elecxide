const flat = require('./flat.js');

module.exports = flat({
  name: 'flat_verilog',
  // `\bus[0] ` のように、記号を名前に使える
  word: token(choice(/[A-Za-z_][A-Za-z0-9_$]*/, /\\[^\s]+/)),
  // `typedef` した型の名前は、`_t` で終わるのが習わし
  type: /[A-Za-z_][A-Za-z0-9_$]*_t/,
  names: /[A-Za-z_][A-Za-z0-9_$]*/,
  definers: ['module', 'interface', 'program', 'package', 'class', 'task', 'primitive', 'modport'],
  skips: $ => [alias(choice('automatic', 'static'), $.keyword)],
  keywords: flat.words(`
    accept_on alias always always_comb always_ff always_latch and assert assign assume automatic before begin bind bins
    binsof break buf bufif0 bufif1 case casex casez cell checker class clocking cmos config const constraint context
    continue cover covergroup coverpoint cross deassign default defparam design disable dist do edge else end endcase
    endchecker endclass endclocking endconfig endfunction endgenerate endgroup endinterface endmodule endpackage
    endprimitive endprogram endproperty endsequence endspecify endtable endtask enum eventually expect export extends
    extern final first_match for force foreach forever fork forkjoin function generate genvar global highz0 highz1 if iff
    ifnone ignore_bins illegal_bins implements implies import incdir include initial inout input inside instance interconnect
    interface intersect join join_any join_none large let liblist library local localparam macromodule matches medium
    modport module nand negedge nettype new nexttime nmos nor noshowcancelled not notif0 notif1 or output package packed
    parameter pmos posedge primitive priority program property protected pull0 pull1 pulldown pullup pulsestyle_ondetect
    pulsestyle_onevent pure rand randc randcase randsequence rcmos ref reject_on release repeat restrict return rnmos
    rpmos rtran rtranif0 rtranif1 s_always s_eventually s_nexttime s_until s_until_with scalared sequence showcancelled
    small soft solve specify specparam static strong strong0 strong1 struct sync_accept_on sync_reject_on
    table tagged task throughout timeprecision timeunit tran tranif0 tranif1 typedef union unique unique0 until until_with
    untyped use var vectored virtual wait wait_order weak weak0 weak1 while wildcard with within xnor xor
  `),
  constants: ['null', 'this', 'super'],
  number: token(choice(
    /([0-9][0-9_]*[ ]?)?'[sS]?[bodhBODH][ ]?[0-9a-fA-F_xXzZ?]+/,
    /'[01xXzZ]/,
    /[0-9][0-9_]*(\.[0-9][0-9_]*)?([eE][+-]?[0-9][0-9_]*|[munpf]?s)?/,
  )),
  operators: token(choice(/[-+*=<>!&|^~?%@#$]+/, '/', '/=', "'", '::', '+:', '-:')),
  comment: /\/\/[^\n]*/,
  others: {
    builtin_type: choice(...flat.words(`
      bit byte chandle event int integer logic longint real realtime reg shortint shortreal signed string supply0 supply1
      time tri tri0 tri1 triand trior trireg unsigned uwire void wand wire wor
    `)),
    attribute: /\(\*([^*)\n]|\*+[^*)\n])*\*+\)/,
    directive: /`[A-Za-z_][A-Za-z0-9_$]*/,
    builtin_function: /\$[A-Za-z_][A-Za-z0-9_$]*/,
  },
});
