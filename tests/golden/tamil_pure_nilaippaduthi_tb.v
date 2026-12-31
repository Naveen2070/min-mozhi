module ___________________________tb;
  reg katikai;
  reg miill;
  reg muulam;
  wire thellivu;

  nilaippatuththi  #(.akalam(3), .urruthi(4)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .muulam(muulam),
    .thellivu(thellivu)
  );

  reg __mimz_done;
  initial begin
    katikai = 0;
    while (__mimz_done !== 1'b1) begin
      #5;
      if (__mimz_done !== 1'b1) katikai = ~katikai;
    end
  end

  initial begin : __mimz_test
    $dumpfile("___________________________tb.vcd");
    $dumpvars(0, ___________________________tb);
    miill = 0;
    muulam = 0;
    #1;
    muulam <= 1;
    #1;
    repeat (8) @(posedge katikai);
    #1;
    if (((thellivu == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(thellivu == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module ___________________________________tb;
  reg katikai;
  reg miill;
  reg muulam;
  wire thellivu;

  nilaippatuththi  #(.akalam(3), .urruthi(4)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .muulam(muulam),
    .thellivu(thellivu)
  );

  reg __mimz_done;
  initial begin
    katikai = 0;
    while (__mimz_done !== 1'b1) begin
      #5;
      if (__mimz_done !== 1'b1) katikai = ~katikai;
    end
  end

  initial begin : __mimz_test
    $dumpfile("___________________________________tb.vcd");
    $dumpvars(0, ___________________________________tb);
    miill = 0;
    muulam = 0;
    #1;
    muulam <= 1;
    #1;
    repeat (2) @(posedge katikai);
    #1;
    muulam <= 0;
    #1;
    repeat (8) @(posedge katikai);
    #1;
    if (((thellivu == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(thellivu == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

