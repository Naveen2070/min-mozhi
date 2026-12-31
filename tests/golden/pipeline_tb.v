module the_product_arrives_three_cycles_late_tb;
  reg clk;
  reg rst;
  reg [8-1:0] a;
  reg [8-1:0] b;
  wire [16-1:0] y;

  Mac _dut_inst (
    .clk(clk),
    .rst(rst),
    .a(a),
    .b(b),
    .y(y)
  );

  reg __mimz_done;
  initial begin
    clk = 0;
    while (__mimz_done !== 1'b1) begin
      #5;
      if (__mimz_done !== 1'b1) clk = ~clk;
    end
  end

  initial begin : __mimz_test
    $dumpfile("the_product_arrives_three_cycles_late_tb.vcd");
    $dumpvars(0, the_product_arrives_three_cycles_late_tb);
    rst = 0;
    a = 0;
    b = 0;
    #1;
    rst <= 1;
    #1;
    repeat (1) @(posedge clk);
    #1;
    rst <= 0;
    #1;
    a <= 3;
    #1;
    b <= 5;
    #1;
    repeat (1) @(posedge clk);
    #1;
    if (((y == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(y == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    repeat (1) @(posedge clk);
    #1;
    if (((y == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(y == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    repeat (1) @(posedge clk);
    #1;
    if (((y == 15)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(y == 15)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

