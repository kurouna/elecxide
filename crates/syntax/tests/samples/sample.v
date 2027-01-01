`timescale 1ns / 1ps
// 数える
module counter #(parameter WIDTH = 8) (
    input  wire clk,
    output reg [WIDTH-1:0] count
);
    /* 複数の
       行 */
    typedef enum logic [1:0] { IDLE, RUN } state_t;
    (* keep *) state_t state;
    always @(posedge clk) begin
        if (count == 8'hFF) $display("full %d\n", count);
        else count <= count + 1'b1;
    end
    assign state_tx = 1'b0;
    adder u_adder (.a(count), .b(8'd1));
endmodule
