module Mac (
    input wire clk,
    input wire rst,
    input wire [(8)-1:0] a,
    input wire [(8)-1:0] b,
    output wire [(16)-1:0] y
);
    reg [((8 + 8))-1:0] __pipe_product_0;
    reg [((8 + 8))-1:0] __pipe_product_1;
    reg [((8 + 8))-1:0] __pipe_product_2;
    wire [((8 + 8))-1:0] product;
    // NOTE (BUG-65, docs/audit/bugs.md): the `initial` register-init line(s) below are simulation/FPGA-only - an ASIC flow has no defined power-on default and will not honor them. The synchronous reset below still applies regardless.
    initial __pipe_product_0 = 0;
    initial __pipe_product_1 = 0;
    initial __pipe_product_2 = 0;
    assign product = __pipe_product_2;
    assign y = product;
    always @(posedge clk) begin
        if (rst) begin
            __pipe_product_0 <= 0;
            __pipe_product_1 <= 0;
            __pipe_product_2 <= 0;
        end else begin
            __pipe_product_0 <= (a * b);
            __pipe_product_1 <= __pipe_product_0;
            __pipe_product_2 <= __pipe_product_1;
        end
    end
endmodule

