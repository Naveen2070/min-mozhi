module ___________________________________________tb;
  reg katikai;
  reg miill;
  reg [4-1:0] katamai;
  wire alai;

  minukki  #(.akalam(4)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .katamai(katamai),
    .alai(alai)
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
    $dumpfile("___________________________________________tb.vcd");
    $dumpvars(0, ___________________________________________tb);
    miill = 0;
    katamai = 0;
    #1;
    katamai <= 0;
    #1;
    repeat (6) @(posedge katikai);
    #1;
    if (((alai == 0)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(alai == 0)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

module ____________________________________________tb;
  reg katikai;
  reg miill;
  reg [4-1:0] katamai;
  wire alai;

  minukki  #(.akalam(4)) _dut_inst (
    .katikai(katikai),
    .miill(miill),
    .katamai(katamai),
    .alai(alai)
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
    $dumpfile("____________________________________________tb.vcd");
    $dumpvars(0, ____________________________________________tb);
    miill = 0;
    katamai = 0;
    #1;
    katamai <= 8;
    #1;
    if (((alai == 1)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(alai == 1)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

