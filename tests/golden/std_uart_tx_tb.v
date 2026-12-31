module uart_idles_high_tb;
  reg clk;
  reg rst;
  reg start;
  reg [8-1:0] data;
  wire tx;
  wire busy;

  UartTx  #(.CLKS_PER_BIT(2)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .start(start),
    .data(data),
    .tx(tx),
    .busy(busy)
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
    $dumpfile("uart_idles_high_tb.vcd");
    $dumpvars(0, uart_idles_high_tb);
    rst = 0;
    start = 0;
    data = 0;
    #1;
    if (((tx == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(tx == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((busy == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(busy == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module uart_begins_a_frame_on_start_tb;
  reg clk;
  reg rst;
  reg start;
  reg [8-1:0] data;
  wire tx;
  wire busy;

  UartTx  #(.CLKS_PER_BIT(2)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .start(start),
    .data(data),
    .tx(tx),
    .busy(busy)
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
    $dumpfile("uart_begins_a_frame_on_start_tb.vcd");
    $dumpvars(0, uart_begins_a_frame_on_start_tb);
    rst = 0;
    start = 0;
    data = 0;
    #1;
    start <= 1;
    #1;
    data <= 'h55;
    #1;
    repeat (1) @(posedge clk);
    #1;
    if (((busy == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(busy == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((tx == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(tx == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module uart_returns_to_idle_after_a_frame_tb;
  reg clk;
  reg rst;
  reg start;
  reg [8-1:0] data;
  wire tx;
  wire busy;

  UartTx  #(.CLKS_PER_BIT(2)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .start(start),
    .data(data),
    .tx(tx),
    .busy(busy)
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
    $dumpfile("uart_returns_to_idle_after_a_frame_tb.vcd");
    $dumpvars(0, uart_returns_to_idle_after_a_frame_tb);
    rst = 0;
    start = 0;
    data = 0;
    #1;
    start <= 1;
    #1;
    data <= 'h55;
    #1;
    repeat (1) @(posedge clk);
    #1;
    start <= 0;
    #1;
    repeat (24) @(posedge clk);
    #1;
    if (((busy == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(busy == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((tx == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(tx == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

