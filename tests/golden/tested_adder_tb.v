module adder_works_tb;
  reg [4-1:0] a;
  reg [4-1:0] b;
  wire [5-1:0] sum;

  Adder  #(.WIDTH(4)) _dut_inst (
    .a(a),
    .b(b),
    .sum(sum)
  );

  reg __mimz_done;

  initial begin : __mimz_test
    $dumpfile("adder_works_tb.vcd");
    $dumpvars(0, adder_works_tb);
    a = 0;
    b = 0;
    #1;
    a <= 5;
    #1;
    b <= 10;
    #1;
    if (((sum == 15)) !== 1'b1) begin
      $display("FAIL: expect %0s failed", "(sum == 15)");
      __mimz_done = 1;
      disable __mimz_test;
    end
    $display("PASS");
    __mimz_done = 1;
  end
endmodule

