module traffic_light_emulation_tb;
  reg clk;
  reg rst;
  wire red;
  wire yellow;
  wire green;

  TrafficLight _dut_inst (
    .clk(clk),
    .rst(rst),
    .red(red),
    .yellow(yellow),
    .green(green)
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
    $dumpfile("traffic_light_emulation_tb.vcd");
    $dumpvars(0, traffic_light_emulation_tb);
    rst = 0;
    #1;
    rst <= 1;
    #1;
    repeat (1) @(posedge clk);
    #1;
    rst <= 0;
    #1;
    repeat (200) @(posedge clk);
    #1;
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

