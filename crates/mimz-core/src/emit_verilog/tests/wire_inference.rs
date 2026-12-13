use super::*;

// `wire x = expr` is the same hardware as `wire x: <type> = expr`.

const INFERRED: &str = "module M(W: int = 8) {
  in a: bits[W]
  in b: bits[W]
  in s: signed[W]
  in f: bit
  out y: bits[W + 1]
  out z: bit
  wire sum = a + b
  wire both = a & b
  wire lt = a < b
  wire cat = {a, b}
  wire low = a[3:0]
  wire wide = extend(a, 12)
  wire pick = if lt { a } else { b }
  wire mag = abs(s)
  y = sum
  z = lt && f
}
";

const WRITTEN: &str = "module M(W: int = 8) {
  in a: bits[W]
  in b: bits[W]
  in s: signed[W]
  in f: bit
  out y: bits[W + 1]
  out z: bit
  wire sum: bits[W + 1] = a + b
  wire both: bits[W] = a & b
  wire lt: bit = a < b
  wire cat: bits[W + W] = {a, b}
  wire low: bits[4] = a[3:0]
  wire wide: bits[12] = extend(a, 12)
  wire pick: bits[W] = if lt { a } else { b }
  wire mag: signed[W + 1] = abs(s)
  y = sum
  z = lt && f
}
";

#[test]
fn an_inferred_wire_emits_the_same_verilog_as_the_written_type() {
    assert_eq!(emit_src(INFERRED), emit_src(WRITTEN));
}

#[test]
fn an_inferred_wire_follows_a_parameter_override() {
    // The width stays an expression over `W`, so an instance that overrides
    // `W` gets the wider wire (a hard-coded width would not).
    let src = "module Inner(W: int = 8) {
  in a: bits[W]
  in b: bits[W]
  out y: bits[W + 1]
  wire sum = a + b
  y = sum
}
module Top {
  in a: bits[16]
  in b: bits[16]
  out y: bits[17]
  let u = Inner(W: 16) { a: a, b: b }
  y = u.y
}
";
    let v = emit_src(src);
    assert!(
        v.contains("W + 1") || v.contains("(W+1)") || v.contains("W+1"),
        "{v}"
    );
}
