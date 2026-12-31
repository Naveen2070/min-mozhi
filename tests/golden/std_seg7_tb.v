module seg7_decodes_3_tb;
  reg [4-1:0] digit;
  wire [7-1:0] seg;

  Seg7 _dut_inst (
    .digit(digit),
    .seg(seg)
  );

  reg __mimz_done;

  initial begin : __mimz_test
    $dumpfile("seg7_decodes_3_tb.vcd");
    $dumpvars(0, seg7_decodes_3_tb);
    digit = 0;
    #1;
    digit <= 3;
    #1;
    if (((seg == 'h4F)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(seg == 'h4F)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module seg7_lights_all_segments_for_8_tb;
  reg [4-1:0] digit;
  wire [7-1:0] seg;

  Seg7 _dut_inst (
    .digit(digit),
    .seg(seg)
  );

  reg __mimz_done;

  initial begin : __mimz_test
    $dumpfile("seg7_lights_all_segments_for_8_tb.vcd");
    $dumpvars(0, seg7_lights_all_segments_for_8_tb);
    digit = 0;
    #1;
    digit <= 8;
    #1;
    if (((seg == 'h7F)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(seg == 'h7F)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module seg7_blanks_a_non_decimal_input_tb;
  reg [4-1:0] digit;
  wire [7-1:0] seg;

  Seg7 _dut_inst (
    .digit(digit),
    .seg(seg)
  );

  reg __mimz_done;

  initial begin : __mimz_test
    $dumpfile("seg7_blanks_a_non_decimal_input_tb.vcd");
    $dumpvars(0, seg7_blanks_a_non_decimal_input_tb);
    digit = 0;
    #1;
    digit <= 'hF;
    #1;
    if (((seg == 'h00)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(seg == 'h00)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

