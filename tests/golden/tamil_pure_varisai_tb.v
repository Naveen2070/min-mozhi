module ____________________tb;
  reg katikai;
  reg miill;
  reg nuzhai;
  reg niikku;
  reg [8-1:0] tharavu;
  wire nirraivu;
  wire kaali;
  wire [8-1:0] vellitharavu;

  varisai  #(.akalam(8), .aazham(4)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .nuzhai(nuzhai),
    .niikku(niikku),
    .tharavu(tharavu),
    .nirraivu(nirraivu),
    .kaali(kaali),
    .vellitharavu(vellitharavu)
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
    $dumpfile("____________________tb.vcd");
    $dumpvars(0, ____________________tb);
    miill = 0;
    nuzhai = 0;
    niikku = 0;
    tharavu = 0;
    #1;
    if (((kaali == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(kaali == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((nirraivu == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(nirraivu == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module _____________________________________tb;
  reg katikai;
  reg miill;
  reg nuzhai;
  reg niikku;
  reg [8-1:0] tharavu;
  wire nirraivu;
  wire kaali;
  wire [8-1:0] vellitharavu;

  varisai  #(.akalam(8), .aazham(4)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .nuzhai(nuzhai),
    .niikku(niikku),
    .tharavu(tharavu),
    .nirraivu(nirraivu),
    .kaali(kaali),
    .vellitharavu(vellitharavu)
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
    $dumpfile("_____________________________________tb.vcd");
    $dumpvars(0, _____________________________________tb);
    miill = 0;
    nuzhai = 0;
    niikku = 0;
    tharavu = 0;
    #1;
    nuzhai <= 1;
    #1;
    tharavu <= 'hA5;
    #1;
    repeat (1) @(posedge katikai);
    #1;
    nuzhai <= 0;
    #1;
    if (((vellitharavu == 'hA5)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(vellitharavu == 'hA5)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    if (((kaali == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(kaali == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module ______________________________tb;
  reg katikai;
  reg miill;
  reg nuzhai;
  reg niikku;
  reg [8-1:0] tharavu;
  wire nirraivu;
  wire kaali;
  wire [8-1:0] vellitharavu;

  varisai  #(.akalam(8), .aazham(4)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .nuzhai(nuzhai),
    .niikku(niikku),
    .tharavu(tharavu),
    .nirraivu(nirraivu),
    .kaali(kaali),
    .vellitharavu(vellitharavu)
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
    $dumpfile("______________________________tb.vcd");
    $dumpvars(0, ______________________________tb);
    miill = 0;
    nuzhai = 0;
    niikku = 0;
    tharavu = 0;
    #1;
    nuzhai <= 1;
    #1;
    tharavu <= 1;
    #1;
    repeat (4) @(posedge katikai);
    #1;
    if (((nirraivu == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(nirraivu == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

