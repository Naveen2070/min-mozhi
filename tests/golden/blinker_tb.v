module blinker_emulation_tb;
  reg clk;
  reg rst;
  wire led;

  Blinker  #(.LIMIT(1000000)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .led(led)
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
    $dumpfile("blinker_emulation_tb.vcd");
    $dumpvars(0, blinker_emulation_tb);
    rst = 0;
    #1;
    rst <= 1;
    #1;
    repeat (1) @(posedge clk);
    #1;
    rst <= 0;
    #1;
    repeat (1000000) @(posedge clk);
    #1;
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

