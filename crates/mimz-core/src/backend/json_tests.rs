//! Unit tests for the Yosys JSON backend: one small design per mapping rule,
//! asserting the cell type, its parameters and the exact connection lists.

use super::json::emit;
use super::tests::{from_ir, lowered};
use serde_json::Value;

/// The emitted JSON for IR text.
fn json_of_ir(text: &str) -> Value {
    let m = crate::ir::parse_line::parse(text).expect("parses");
    parse(&emit(&m).text)
}

/// The emitted JSON for Min-Mozhi source.
fn json_of_src(src: &str, top: Option<&str>) -> Value {
    parse(&emit(&lowered(src, top)).text)
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("not JSON ({e}):\n{text}"))
}

fn module(v: &Value) -> &Value {
    let mods = v["modules"].as_object().expect("modules");
    assert_eq!(mods.len(), 1);
    mods.values().next().unwrap()
}

/// The cells of a given Yosys type.
fn cells_of<'a>(v: &'a Value, ty: &str) -> Vec<&'a Value> {
    module(v)["cells"]
        .as_object()
        .unwrap()
        .values()
        .filter(|c| c["type"] == ty)
        .collect()
}

fn only<'a>(v: &'a Value, ty: &str) -> &'a Value {
    let mut c = cells_of(v, ty);
    assert_eq!(c.len(), 1, "expected one {ty} in {v:#}");
    c.pop().unwrap()
}

fn port_bits<'a>(v: &'a Value, name: &str) -> &'a Value {
    &module(v)["ports"][name]["bits"]
}

fn conn<'a>(c: &'a Value, pin: &str) -> &'a Value {
    &c["connections"][pin]
}

fn param(c: &Value, name: &str) -> String {
    c["parameters"][name].as_str().unwrap().to_string()
}

#[test]
fn a_mux_swaps_its_operands_because_yosys_picks_b_when_s_is_one() {
    // IR: `a` when `sel` is 1. Yosys: `Y = S ? B : A`.
    let v = json_of_ir(
        "module m\nport in s[0:1]\nport in a[0:4]\nport in b[0:4]\nport out o[0:4]\n\ncell $mux :0 a=a[0:4] b=b[0:4] out=o[0:4] sel=s[0:1]\n",
    );
    let c = only(&v, "$mux");
    assert_eq!(conn(c, "A"), port_bits(&v, "b"));
    assert_eq!(conn(c, "B"), port_bits(&v, "a"));
    assert_eq!(conn(c, "S"), port_bits(&v, "s"));
    assert_eq!(conn(c, "Y"), port_bits(&v, "o"));
    assert_eq!(param(c, "WIDTH"), format!("{:032b}", 4));
}

#[test]
fn net_n_is_json_bit_n_plus_two_and_widths_are_32_digit_binary() {
    let v = json_of_ir(
        "module m\nport in a[0:4]\nport in b[0:4]\nport out o[0:4]\n\ncell $and :0 a=a[0:4] b=b[0:4] out=o[0:4]\n",
    );
    assert_eq!(port_bits(&v, "a"), &serde_json::json!([2, 3, 4, 5]));
    let c = only(&v, "$and");
    assert_eq!(param(c, "Y_WIDTH"), format!("{:032b}", 4));
    assert_eq!(c["port_directions"]["Y"], "output");
    assert_eq!(c["port_directions"]["A"], "input");
}

#[test]
fn a_signed_comparison_sets_both_signed_flags() {
    let s = json_of_ir(
        "module m\nport in a[0:8]\nport in b[0:8]\nport out o[0:1]\n\ncell $lt[signed] :0 a=a[0:8] b=b[0:8] out=o[0:1]\n",
    );
    let c = only(&s, "$lt");
    assert_eq!(param(c, "A_SIGNED"), format!("{:032b}", 1));
    assert_eq!(param(c, "B_SIGNED"), format!("{:032b}", 1));
    let u = json_of_ir(
        "module m\nport in a[0:8]\nport in b[0:8]\nport out o[0:1]\n\ncell $lt :0 a=a[0:8] b=b[0:8] out=o[0:1]\n",
    );
    assert_eq!(param(only(&u, "$lt"), "A_SIGNED"), format!("{:032b}", 0));
}

#[test]
fn signed_arithmetic_sign_extends_both_operands_in_the_connection_list() {
    // `ir::exec`: signed when either pin is, applied to both.
    let v = json_of_ir(
        "module m\nport in a[0:8]\nport in b[0:8]\nport out o[0:9]\n\ncell $add :0 a=a[0:8]s b=b[0:8] out=o[0:9]s\n",
    );
    let c = only(&v, "$add");
    let (a, b) = (port_bits(&v, "a"), port_bits(&v, "b"));
    assert_eq!(conn(c, "A").as_array().unwrap().len(), 9);
    assert_eq!(conn(c, "A")[8], a[7], "a sign-extends");
    assert_eq!(conn(c, "B")[8], b[7], "b is read signed too");
}

#[test]
fn unsigned_arithmetic_zero_extends_both_operands() {
    let v = json_of_ir(
        "module m\nport in a[0:8]\nport in b[0:8]\nport out o[0:9]\n\ncell $add :0 a=a[0:8] b=b[0:8] out=o[0:9]\n",
    );
    let c = only(&v, "$add");
    assert_eq!(conn(c, "A")[8], "0");
    assert_eq!(conn(c, "B")[8], "0");
}

#[test]
fn a_left_shift_extends_its_operand_by_its_signedness() {
    for (sign, msb_is_operand) in [("s", true), ("", false)] {
        let v = json_of_ir(&format!(
            "module m\nport in a[0:8]\nport in b[0:3]\nport out o[0:16]\n\ncell $shl :0 a=a[0:8]{sign} b=b[0:3] out=o[0:16]\n"
        ));
        let c = only(&v, "$shl");
        let a = conn(c, "A").as_array().unwrap();
        assert_eq!(a.len(), 16);
        if msb_is_operand {
            assert_eq!(a[15], a[7], "a signed operand sign-extends");
        } else {
            assert_eq!(a[15], "0", "an unsigned operand zero-extends");
        }
        assert_eq!(param(c, "B_WIDTH"), format!("{:032b}", 3));
    }
}

#[test]
fn a_constant_makes_no_cell_and_a_constant_output_port_is_constant_bits() {
    // 509 = 0b1_1111_1101, LSB first: 1 0 1 1 1 1 1 1 1.
    let v = json_of_ir("module m\nport out o[0:9]\n\ncell $const[9'd509] :0 out=o[0:9]\n");
    assert!(module(&v)["cells"].as_object().unwrap().is_empty());
    assert_eq!(
        port_bits(&v, "o"),
        &serde_json::json!(["1", "0", "1", "1", "1", "1", "1", "1", "1"])
    );
}

#[test]
fn a_constant_feeding_a_cell_is_inlined_as_constant_bits() {
    let v = json_of_ir(
        "module m\nport in a[0:4]\nport out o[0:5]\n\ncell $const[4'd5] :0 out={9,10,11,12}\ncell $add :1 a=a[0:4] b={9,10,11,12} out=o[0:5]\n",
    );
    assert_eq!(
        conn(only(&v, "$add"), "B"),
        &serde_json::json!(["1", "0", "1", "0", "0"])
    );
}

#[test]
fn an_output_port_that_is_an_input_shares_its_net_ids() {
    let v = json_of_src(
        "module M {\n  in a: bits[2]\n  out q: bits[2]\n  q = a\n}\n",
        None,
    );
    assert_eq!(port_bits(&v, "a"), port_bits(&v, "q"));
    assert!(module(&v)["cells"].as_object().unwrap().is_empty());
}

#[test]
fn a_register_is_a_dff_with_the_clock_polarity_and_its_power_on_value() {
    let src = |edge: &str| {
        format!(
            "module M {{\n  clock clk\n  reset rst\n  in d: bits[4]\n  out q: bits[4]\n  reg r: bits[4] = 5\n  on {edge}(clk) {{\n    r <- d\n  }}\n  q = r\n}}\n"
        )
    };
    let rise = json_of_src(&src("rise"), None);
    let c = only(&rise, "$dff");
    assert_eq!(param(c, "CLK_POLARITY"), "1");
    assert_eq!(conn(c, "CLK"), port_bits(&rise, "clk"));
    let fall = json_of_src(&src("fall"), None);
    assert_eq!(param(only(&fall, "$dff"), "CLK_POLARITY"), "0");
    // Power-on is the declared value: `init` on the register's wire.
    let init = module(&rise)["netnames"]
        .as_object()
        .unwrap()
        .values()
        .find_map(|n| n["attributes"]["init"].as_str())
        .expect("a netname carries init");
    assert_eq!(init, "0101", "5, MSB first");
}

#[test]
fn an_async_reset_register_is_an_adff_with_its_reset_value() {
    let v = json_of_src(
        "module M {\n  clock clk\n  async reset rst\n  in d: bits[4]\n  out q: bits[4]\n  reg r: bits[4] = 5\n  on rise(clk) {\n    r <- d\n  }\n  q = r\n}\n",
        None,
    );
    let c = only(&v, "$adff");
    assert_eq!(param(c, "ARST_VALUE"), "0101", "5, MSB first");
    assert_eq!(param(c, "ARST_POLARITY"), "1");
    assert_eq!(conn(c, "ARST"), port_bits(&v, "rst"));
    assert!(cells_of(&v, "$dff").is_empty());
}

const REG_RAM: &str = "module M {\n  clock clk\n  reset rst\n  in we: bit\n  in wa: bits[8]\n  in wd: bits[8]\n  in ra: bits[8]\n  out q: bits[8]\n  mem m: bits[8][256] = 0\n  reg r: bits[8] = 0\n  on rise(clk) {\n    if we {\n      m[wa] <- wd\n    }\n    r <- m[ra]\n  }\n  q = r\n}\n";

#[test]
fn a_memory_is_one_mem_v2_with_an_asynchronous_read_port() {
    let v = json_of_src(REG_RAM, None);
    let c = only(&v, "$mem_v2");
    assert_eq!(param(c, "SIZE"), format!("{:032b}", 256));
    assert_eq!(param(c, "ABITS"), format!("{:032b}", 8));
    assert_eq!(param(c, "WIDTH"), format!("{:032b}", 8));
    assert_eq!(param(c, "RD_PORTS"), format!("{:032b}", 1));
    assert_eq!(param(c, "WR_PORTS"), format!("{:032b}", 1));
    assert_eq!(param(c, "RD_CLK_ENABLE"), "0", "the read is asynchronous");
    assert_eq!(param(c, "WR_CLK_ENABLE"), "1");
    assert_eq!(param(c, "INIT").len(), 256 * 8);
    assert_eq!(
        conn(c, "WR_EN").as_array().unwrap().len(),
        8,
        "one enable per data bit"
    );
    // 256 words, an 8-bit address: every address exists, so no guard cells.
    assert!(cells_of(&v, "$lt").is_empty());
}

#[test]
fn a_memory_whose_depth_is_not_a_power_of_two_guards_both_ports() {
    let v = json_of_src(
        "module M {\n  clock clk\n  in we: bit\n  in wa: bits[3]\n  in wd: bits[8]\n  in ra: bits[3]\n  out q: bits[8]\n  mem m: bits[8][5] = 7\n  on rise(clk) {\n    if we {\n      m[wa] <- wd\n    }\n  }\n  q = m[ra]\n}\n",
        None,
    );
    let c = only(&v, "$mem_v2");
    assert_eq!(param(c, "ABITS"), format!("{:032b}", 3));
    // Init 7 in each of 5 words, word 0 at the least-significant end.
    assert_eq!(param(c, "INIT"), "00000111".repeat(5));
    assert_eq!(cells_of(&v, "$lt").len(), 2, "one guard per port");
    // Out of range reads the seed: the guard `$mux` has the seed on A (S = 0).
    let seed = serde_json::json!(["1", "1", "1", "0", "0", "0", "0", "0"]);
    let guards = cells_of(&v, "$mux")
        .into_iter()
        .filter(|c| conn(c, "A") == &seed)
        .count();
    assert_eq!(guards, 1, "one read port, one guard mux with the seed on A");
    assert_eq!(
        cells_of(&v, "$and").len(),
        1,
        "write enable is gated by the guard"
    );
}

#[test]
fn a_rom_has_no_write_port() {
    let v = json_of_src(
        "module M {\n  in ra: bits[2]\n  out q: bits[8]\n  mem m: bits[8][4] = 9\n  q = m[ra]\n}\n",
        None,
    );
    let c = only(&v, "$mem_v2");
    assert_eq!(param(c, "WR_PORTS"), format!("{:032b}", 0));
    assert!(
        conn(c, "WR_EN").as_array().is_none_or(|a| a.is_empty())
            || c["connections"].get("WR_EN").is_none()
    );
}

#[test]
fn an_extern_is_a_cell_of_its_verilog_name_with_parameters_and_directions() {
    let v = json_of_src(
        "extern module Pll = \"PLL_HARD_IP_v2\" {\n  doc: \"x\"\n  clock clk_in\n  out clk_out: bit\n}\n\nmodule AliasDemo {\n  clock sysclk\n  out fast_clk: bit\n  let u = Pll() { clk_in: sysclk }\n  fast_clk = u.clk_out\n}\n",
        Some("AliasDemo"),
    );
    let c = only(&v, "PLL_HARD_IP_v2");
    assert_eq!(c["port_directions"]["clk_in"], "input");
    assert_eq!(c["port_directions"]["clk_out"], "output");
    assert_eq!(conn(c, "clk_in"), port_bits(&v, "sysclk"));
}

#[test]
fn an_extern_parameter_is_a_json_integer() {
    let v = json_of_src(
        "extern module Pll(MULT: int = 2) {\n  doc: \"x\"\n  clock clk_in\n  out clk_out: bit\n}\n\nmodule D {\n  clock sysclk\n  out f: bit\n  let u = Pll(MULT: 4) { clk_in: sysclk }\n  f = u.clk_out\n}\n",
        Some("D"),
    );
    assert_eq!(only(&v, "Pll")["parameters"]["MULT"], 4);
}

#[test]
fn the_top_module_is_marked_and_ports_follow_the_verilog_backends_names() {
    let m = lowered(
        "module M {\n  in a: bits[2]\n  out q: bits[2]\n  q = a\n}\n",
        None,
    );
    let (j, v) = (emit(&m), super::verilog::emit(&m));
    assert_eq!(j.ports, v.ports, "one PCF fits either netlist");
    assert_eq!(j.top, v.top);
    let doc = parse(&j.text);
    assert_eq!(module(&doc)["attributes"]["top"], format!("{:032b}", 1));
}

#[test]
fn the_output_is_deterministic() {
    let m = lowered(REG_RAM, None);
    assert_eq!(emit(&m).text, emit(&m).text);
    let _ = from_ir; // shared helper, imported for symmetry with `tests`
}
