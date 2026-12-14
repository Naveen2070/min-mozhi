use super::*;

// `pipeline(expr, stages = N, clock = c)` is the same hardware as the stage
// registers written by hand.

const PIPELINED: &str = "module M {
  clock clk
  reset rst
  in a: bits[8]
  in b: bits[8]
  out y: bits[16]
  wire p = pipeline(a * b, stages = 3, clock = clk)
  y = p
}
";

const BY_HAND: &str = "module M {
  clock clk
  reset rst
  in a: bits[8]
  in b: bits[8]
  out y: bits[16]
  reg __pipe_p_0: bits[8 + 8] = 0
  reg __pipe_p_1: bits[8 + 8] = 0
  reg __pipe_p_2: bits[8 + 8] = 0
  on rise(clk) {
    __pipe_p_0 <- a * b
    __pipe_p_1 <- __pipe_p_0
    __pipe_p_2 <- __pipe_p_1
  }
  wire p: bits[8 + 8] = __pipe_p_2
  y = p
}
";

#[test]
fn a_pipeline_emits_the_same_verilog_as_the_registers_written_by_hand() {
    assert_eq!(emit_src(PIPELINED), emit_src(BY_HAND));
}

#[test]
fn a_pipeline_has_one_register_per_stage_and_one_clocked_block() {
    let v = emit_src(PIPELINED);
    assert_eq!(v.matches("reg [").count(), 3, "{v}");
    assert_eq!(v.matches("always @(posedge clk)").count(), 1, "{v}");
}
