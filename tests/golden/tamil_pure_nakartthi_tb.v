module _________________________________tb;
  reg [4-1:0] tharavu;
  wire [8-1:0] maarrilinakarvu;
  wire [8-1:0] allavunakarvu;
  wire [8-1:0] maarrinakarvu;

  nakarththi  #(.allavu(2)) _dut_inst (
    .tharavu(tharavu),
    .maarrilinakarvu(maarrilinakarvu),
    .allavunakarvu(allavunakarvu),
    .maarrinakarvu(maarrinakarvu)
  );

  reg __mimz_done;

  initial begin : __mimz_test
    $dumpfile("_________________________________tb.vcd");
    $dumpvars(0, _________________________________tb);
    tharavu = 0;
    #1;
    tharavu <= 3;
    #1;
    if (((maarrilinakarvu == 8)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(maarrilinakarvu == 8)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((allavunakarvu == 12)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(allavunakarvu == 12)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((maarrinakarvu == 12)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(maarrinakarvu == 12)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

