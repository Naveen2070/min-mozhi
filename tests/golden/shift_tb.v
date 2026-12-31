module shift_widens_past_the_operand_width_tb;
  reg [4-1:0] din;
  wire [8-1:0] literal_shift;
  wire [8-1:0] param_shift;
  wire [8-1:0] var_shift;

  Shift  #(.AMOUNT(2)) _dut_inst (
    .din(din),
    .literal_shift(literal_shift),
    .param_shift(param_shift),
    .var_shift(var_shift)
  );

  reg __mimz_done;

  initial begin : __mimz_test
    $dumpfile("shift_widens_past_the_operand_width_tb.vcd");
    $dumpvars(0, shift_widens_past_the_operand_width_tb);
    din = 0;
    #1;
    din <= 3;
    #1;
    if (((literal_shift == 8)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(literal_shift == 8)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((param_shift == 12)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(param_shift == 12)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((var_shift == 12)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(var_shift == 12)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

