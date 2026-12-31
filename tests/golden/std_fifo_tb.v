module fifo_starts_empty_tb;
  reg clk;
  reg rst;
  reg push;
  reg pop;
  reg [8-1:0] din;
  wire full;
  wire empty;
  wire [8-1:0] dout;

  Fifo  #(.WIDTH(8), .DEPTH(4)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .push(push),
    .pop(pop),
    .din(din),
    .full(full),
    .empty(empty),
    .dout(dout)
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
    $dumpfile("fifo_starts_empty_tb.vcd");
    $dumpvars(0, fifo_starts_empty_tb);
    rst = 0;
    push = 0;
    pop = 0;
    din = 0;
    #1;
    if (((empty == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(empty == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((full == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(full == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module fifo_round_trips_a_byte_tb;
  reg clk;
  reg rst;
  reg push;
  reg pop;
  reg [8-1:0] din;
  wire full;
  wire empty;
  wire [8-1:0] dout;

  Fifo  #(.WIDTH(8), .DEPTH(4)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .push(push),
    .pop(pop),
    .din(din),
    .full(full),
    .empty(empty),
    .dout(dout)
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
    $dumpfile("fifo_round_trips_a_byte_tb.vcd");
    $dumpvars(0, fifo_round_trips_a_byte_tb);
    rst = 0;
    push = 0;
    pop = 0;
    din = 0;
    #1;
    push <= 1;
    #1;
    din <= 'hA5;
    #1;
    repeat (1) @(posedge clk);
    #1;
    push <= 0;
    #1;
    if (((dout == 'hA5)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(dout == 'hA5)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((empty == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(empty == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module fifo_fills_up_tb;
  reg clk;
  reg rst;
  reg push;
  reg pop;
  reg [8-1:0] din;
  wire full;
  wire empty;
  wire [8-1:0] dout;

  Fifo  #(.WIDTH(8), .DEPTH(4)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .push(push),
    .pop(pop),
    .din(din),
    .full(full),
    .empty(empty),
    .dout(dout)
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
    $dumpfile("fifo_fills_up_tb.vcd");
    $dumpvars(0, fifo_fills_up_tb);
    rst = 0;
    push = 0;
    pop = 0;
    din = 0;
    #1;
    push <= 1;
    #1;
    din <= 1;
    #1;
    repeat (4) @(posedge clk);
    #1;
    if (((full == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(full == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

