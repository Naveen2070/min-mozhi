module pwm_holds_low_at_zero_duty_tb;
  reg clk;
  reg rst;
  reg [4-1:0] duty;
  wire pwm;

  Pwm  #(.WIDTH(4)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .duty(duty),
    .pwm(pwm)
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
    $dumpfile("pwm_holds_low_at_zero_duty_tb.vcd");
    $dumpvars(0, pwm_holds_low_at_zero_duty_tb);
    rst = 0;
    duty = 0;
    #1;
    duty <= 0;
    #1;
    repeat (6) @(posedge clk);
    #1;
    if (((pwm == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(pwm == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module pwm_leads_each_period_high_for_non_zero_duty_tb;
  reg clk;
  reg rst;
  reg [4-1:0] duty;
  wire pwm;

  Pwm  #(.WIDTH(4)) _dut_inst (
    .clk(clk),
    .rst(rst),
    .duty(duty),
    .pwm(pwm)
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
    $dumpfile("pwm_leads_each_period_high_for_non_zero_duty_tb.vcd");
    $dumpvars(0, pwm_leads_each_period_high_for_non_zero_duty_tb);
    rst = 0;
    duty = 0;
    #1;
    duty <= 8;
    #1;
    if (((pwm == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(pwm == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

