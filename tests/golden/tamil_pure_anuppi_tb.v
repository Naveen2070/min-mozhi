module _______________tb;
  reg katikai;
  reg miill;
  reg thotangku;
  reg [8-1:0] tharavu;
  wire vari;
  wire veelai;

  anuppi  #(.kannakku(2)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .thotangku(thotangku),
    .tharavu(tharavu),
    .vari(vari),
    .veelai(veelai)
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
    $dumpfile("_______________tb.vcd");
    $dumpvars(0, _______________tb);
    miill = 0;
    thotangku = 0;
    tharavu = 0;
    #1;
    if (((vari == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(vari == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((veelai == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(veelai == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module ______________________________________________tb;
  reg katikai;
  reg miill;
  reg thotangku;
  reg [8-1:0] tharavu;
  wire vari;
  wire veelai;

  anuppi  #(.kannakku(2)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .thotangku(thotangku),
    .tharavu(tharavu),
    .vari(vari),
    .veelai(veelai)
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
    $dumpfile("______________________________________________tb.vcd");
    $dumpvars(0, ______________________________________________tb);
    miill = 0;
    thotangku = 0;
    tharavu = 0;
    #1;
    thotangku <= 1;
    #1;
    tharavu <= 'h55;
    #1;
    repeat (1) @(posedge katikai);
    #1;
    if (((veelai == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(veelai == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((vari == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(vari == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module __________________________________________tb;
  reg katikai;
  reg miill;
  reg thotangku;
  reg [8-1:0] tharavu;
  wire vari;
  wire veelai;

  anuppi  #(.kannakku(2)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .thotangku(thotangku),
    .tharavu(tharavu),
    .vari(vari),
    .veelai(veelai)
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
    $dumpfile("__________________________________________tb.vcd");
    $dumpvars(0, __________________________________________tb);
    miill = 0;
    thotangku = 0;
    tharavu = 0;
    #1;
    thotangku <= 1;
    #1;
    tharavu <= 'h55;
    #1;
    repeat (1) @(posedge katikai);
    #1;
    thotangku <= 0;
    #1;
    repeat (24) @(posedge katikai);
    #1;
    if (((veelai == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(veelai == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((vari == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(vari == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

