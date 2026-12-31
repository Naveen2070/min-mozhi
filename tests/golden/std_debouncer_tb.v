module debouncer_settles_after_a_steady_input_tb;
  reg clk;
  reg rst;
  reg raw;
  wire stable;

  Debouncer  #(.WIDTH(3), .STABLE(4)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .raw(raw),
    .stable(stable)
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
    $dumpfile("debouncer_settles_after_a_steady_input_tb.vcd");
    $dumpvars(0, debouncer_settles_after_a_steady_input_tb);
    rst = 0;
    raw = 0;
    #1;
    raw <= 1;
    #1;
    repeat (8) @(posedge clk);
    #1;
    if (((stable == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(stable == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module debouncer_rejects_a_short_glitch_tb;
  reg clk;
  reg rst;
  reg raw;
  wire stable;

  Debouncer  #(.WIDTH(3), .STABLE(4)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .raw(raw),
    .stable(stable)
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
    $dumpfile("debouncer_rejects_a_short_glitch_tb.vcd");
    $dumpvars(0, debouncer_rejects_a_short_glitch_tb);
    rst = 0;
    raw = 0;
    #1;
    raw <= 1;
    #1;
    repeat (2) @(posedge clk);
    #1;
    raw <= 0;
    #1;
    repeat (8) @(posedge clk);
    #1;
    if (((stable == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(stable == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

