module ________3______________tb;
  reg [4-1:0] ilakkam;
  wire [7-1:0] kaatsi;

  ennkaatti _dut_inst (
    .ilakkam(ilakkam),
    .kaatsi(kaatsi)
  );

  reg __mimz_done;

  initial begin : __mimz_test
    $dumpfile("________3______________tb.vcd");
    $dumpvars(0, ________3______________tb);
    ilakkam = 0;
    #1;
    ilakkam <= 3;
    #1;
    if (((kaatsi == 'h4F)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(kaatsi == 'h4F)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module _8_______________________________________tb;
  reg [4-1:0] ilakkam;
  wire [7-1:0] kaatsi;

  ennkaatti _dut_inst (
    .ilakkam(ilakkam),
    .kaatsi(kaatsi)
  );

  reg __mimz_done;

  initial begin : __mimz_test
    $dumpfile("_8_______________________________________tb.vcd");
    $dumpvars(0, _8_______________________________________tb);
    ilakkam = 0;
    #1;
    ilakkam <= 8;
    #1;
    if (((kaatsi == 'h7F)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(kaatsi == 'h7F)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module _______________________________________tb;
  reg [4-1:0] ilakkam;
  wire [7-1:0] kaatsi;

  ennkaatti _dut_inst (
    .ilakkam(ilakkam),
    .kaatsi(kaatsi)
  );

  reg __mimz_done;

  initial begin : __mimz_test
    $dumpfile("_______________________________________tb.vcd");
    $dumpvars(0, _______________________________________tb);
    ilakkam = 0;
    #1;
    ilakkam <= 'hF;
    #1;
    if (((kaatsi == 'h00)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(kaatsi == 'h00)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

