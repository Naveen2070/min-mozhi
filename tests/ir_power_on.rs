//! A register powers on at its declared reset value in the IR and in both
//! netlists, as it does in `mimz compile`'s Verilog.

use mimz_core::ir::exec::Executor;

const SRC: &str = "module P {
  clock clk
  reset rst
  in d: bits[4]
  out q: bits[4]
  out n: signed[4]
  reg r: bits[4] = 5
  reg s: signed[4] = 0 - 2
  on rise(clk) {
    r <- d
    s <- s
  }
  q = r
  n = s
}
";

#[test]
fn registers_start_at_their_declared_values() {
    let tokens = mimz_core::lexer::lex(SRC).unwrap();
    let file = mimz_core::parser::parse(tokens).unwrap();
    mimz_core::checker::check(std::slice::from_ref(&file)).unwrap();
    let design = mimz_core::elaborate::elaborate(&file, Some("P"), &Default::default()).unwrap();
    let module = mimz_core::ir::lower(&design);

    let ex = Executor::new(&module);
    assert_eq!(ex.get_output("q").bits_small_or_zero(), 5);
    assert_eq!(ex.get_output("n").bits_small_or_zero(), 0b1110);

    let verilog = mimz_core::backend::verilog::emit(&module).text;
    assert!(verilog.contains("= 4'b0101;"), "{verilog}");
    assert!(verilog.contains("= 4'b1110;"), "{verilog}");
}
