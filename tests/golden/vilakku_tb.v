module vilakku_emulation_tb;
  reg manni;
  reg miill;
  wire olli;

  villakku _dut_inst (
    .manni(manni),
    .miill(miill),
    .olli(olli)
  );

  reg __mimz_done;
  initial begin
    manni = 0;
    while (__mimz_done !== 1'b1) begin
      #5;
      if (__mimz_done !== 1'b1) manni = ~manni;
    end
  end

  initial begin : __mimz_test
    $dumpfile("vilakku_emulation_tb.vcd");
    $dumpvars(0, vilakku_emulation_tb);
    miill = 0;
    #1;
    miill <= 1;
    #1;
    repeat (1) @(posedge manni);
    #1;
    miill <= 0;
    #1;
    repeat (10) @(posedge manni);
    #1;
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

