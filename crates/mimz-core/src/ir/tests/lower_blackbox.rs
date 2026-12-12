use super::{ident, w};
use crate::ast::Dir;
use crate::elaborate::{Design, ExternInstance, Signal};
use crate::ir::opt::{eliminate_dead_cells, fold_constants, simplify_muxes};
use crate::ir::validate::validate;
use crate::ir::{Cell, CellKind, lower};
use crate::span::Span;
use std::collections::BTreeMap;

/// The instance's own `let u = Pll() { .. }` span — arbitrary but non-
/// default, so a test relying on it can't pass by accident against
/// `Span::default()`.
const INST_SPAN: Span = Span { start: 10, end: 42 };

/// A design with one `extern module Pll` instance `u`, wired exactly as
/// `elaborate::flatten_extern_instance` would flatten
/// `let u = Pll() { clk_in: clk }` in `warn` `SimMode`: an input wire
/// `u_clk_in` driven by the connection expression, and a driverless output
/// wire `u_clk_out` recorded in `unknown_signals`.
pub(super) fn pll_design() -> Design {
    let mut comb = BTreeMap::new();
    comb.insert("u_clk_in".to_string(), ident("clk"));
    Design {
        module: "top".to_string(),
        consts: BTreeMap::new(),
        inputs: vec![Signal {
            name: "clk".into(),
            width: w(1),
        }],
        outputs: vec![],
        wires: vec![
            Signal {
                name: "u_clk_in".into(),
                width: w(1),
            },
            Signal {
                name: "u_clk_out".into(),
                width: w(1),
            },
        ],
        regs: vec![],
        mems: vec![],
        comb,
        procs: vec![],
        clocks: vec![],
        resets: vec![],
        funcs: Default::default(),
        unknown_signals: std::iter::once("u_clk_out".to_string()).collect(),
        extern_instances: vec![ExternInstance {
            module_name: "Pll".to_string(),
            verilog_name: "Pll".into(),
            aliased: false,
            params: vec![],
            ports: vec![
                (
                    "clk_in".to_string(),
                    Signal {
                        name: "u_clk_in".into(),
                        width: w(1),
                    },
                    Dir::In,
                ),
                (
                    "clk_out".to_string(),
                    Signal {
                        name: "u_clk_out".into(),
                        width: w(1),
                    },
                    Dir::Out,
                ),
            ],
            span: INST_SPAN,
        }],
        asserts: vec![],
        covers: vec![],
    }
}

#[test]
fn lowers_extern_instance_to_one_blackbox_cell_with_matching_pins() {
    let design = pll_design();
    let module = lower(&design);

    let blackboxes: Vec<&Cell> = module
        .cells
        .iter()
        .filter(|c| matches!(c.kind, CellKind::BlackBox { .. }))
        .collect();
    assert_eq!(blackboxes.len(), 1, "expected exactly one BlackBox cell");
    let bb = blackboxes[0];
    let CellKind::BlackBox { module_name, .. } = &bb.kind else {
        unreachable!()
    };
    assert_eq!(module_name, "Pll");
    assert_eq!(
        bb.span, INST_SPAN,
        "the cell traces back to the instantiation's own span, not a dummy default"
    );

    assert_eq!(
        bb.pins.len(),
        2,
        "exactly the declared port list, no extra pins"
    );
    assert_eq!(bb.pins["clk_in"].width(), 1);
    assert_eq!(bb.pins["clk_out"].width(), 1);

    // `clk_in` traces to the module's own `clk` input net (its comb driver
    // is `Ident("clk")`, so lowering resolves it to the same Bits).
    let clk_bits = &module.ports.iter().find(|(n, ..)| n == "clk").unwrap().1;
    assert_eq!(&bb.pins["clk_in"], clk_bits);

    // `clk_out` is driverless (an extern output, in `unknown_signals`) —
    // still a real, distinct net, freshly allocated for this pin.
    assert_ne!(bb.pins["clk_out"], bb.pins["clk_in"]);
}

#[test]
fn a_lowered_extern_instance_validates_clean() {
    let module = lower(&pll_design());

    assert_eq!(validate(&module), Vec::new());
}

#[test]
fn a_lowered_extern_instance_survives_the_optimizer() {
    let mut module = lower(&pll_design());

    // `|`, not `||`: every pass runs every round.
    while fold_constants(&mut module)
        | simplify_muxes(&mut module)
        | eliminate_dead_cells(&mut module)
    {}

    assert_eq!(validate(&module), Vec::new());
    assert!(
        module
            .cells
            .iter()
            .any(|c| matches!(c.kind, CellKind::BlackBox { .. })),
        "black boxes are never removed"
    );
}

const PLL_SRC: &str = "extern module Pll(MULT: int = 2) {\n  doc: \"x\"\n  clock clk_in\n  out clk_out: bit\n  out locked: bit\n}\n\nmodule ExternDemo {\n  clock sysclk\n  out fast_clk: bit\n  out pll_ok: bit\n  let u = Pll(MULT: 4) { clk_in: sysclk }\n  fast_clk = u.clk_out\n  pll_ok = u.locked\n}\n";

fn the_blackbox(m: &crate::ir::Module) -> &crate::ir::Cell {
    m.cells
        .iter()
        .find(|c| matches!(c.kind, CellKind::BlackBox { .. }))
        .expect("one BlackBox")
}

#[test]
fn an_extern_clock_input_is_a_blackbox_pin() {
    let m = super::lower_ok(PLL_SRC);
    let bb = the_blackbox(&m);
    let sysclk = &m.ports.iter().find(|(n, ..)| n == "sysclk").unwrap().1;
    assert_eq!(bb.pins.get("clk_in"), Some(sysclk));
    assert!(crate::ir::validate::validate(&m).is_empty());
}

#[test]
fn an_extern_instance_carries_its_parameters() {
    let m = super::lower_ok(PLL_SRC);
    let CellKind::BlackBox {
        params,
        verilog_name,
        ..
    } = &the_blackbox(&m).kind
    else {
        unreachable!()
    };
    assert_eq!(params, &vec![("MULT".to_string(), 4)]);
    assert_eq!(verilog_name, "Pll");
}

#[test]
fn an_extern_alias_carries_its_verilog_name() {
    let src = "extern module Pll = \"PLL_HARD_IP_v2\" {\n  clock clk_in\n  out clk_out: bit\n}\n\nmodule AliasDemo {\n  clock sysclk\n  out fast_clk: bit\n  let u = Pll() { clk_in: sysclk }\n  fast_clk = u.clk_out\n}\n";
    let m = super::lower_ok(src);
    let CellKind::BlackBox {
        module_name,
        verilog_name,
        ..
    } = &the_blackbox(&m).kind
    else {
        unreachable!()
    };
    assert_eq!(
        (module_name.as_str(), verilog_name.as_str()),
        ("Pll", "PLL_HARD_IP_v2")
    );
}

/// An extern's clock connected to a non-identifier is S0133, exactly like a
/// real child's (one shared `clock_parent` helper in `elaborate::instance`).
/// `mimz check` never reaches it: the checker rejects the same source first
/// (E0401, a `bit` expression wired to a clock port), so S0133 is the defensive
/// answer on the checker-less paths (`mimz sim`, `mimz test`), which is why this
/// test calls `elaborate` directly without `check`.
#[test]
fn an_extern_clock_connected_to_a_non_identifier_is_s0133() {
    let src = "extern module Pll {\n  clock clk_in\n  out clk_out: bit\n}\n\nmodule M {\n  in a: bit\n  in b: bit\n  out y: bit\n  let u = Pll() { clk_in: a & b }\n  y = u.clk_out\n}\n";
    let file = crate::parser::parse(crate::lexer::lex(src).expect("lexes")).expect("parses");
    let err = crate::elaborate::elaborate_project_with_mode(
        std::slice::from_ref(&file),
        Some("M"),
        &BTreeMap::new(),
        crate::elaborate::SimMode::Lower,
    )
    .expect_err("a non-identifier extern clock connection must be rejected");
    assert_eq!(err.code, Some("S0133"), "{}", err.msg);
}

fn aliased_flag(src: &str) -> bool {
    let m = super::lower_ok(src);
    let CellKind::BlackBox { aliased, .. } = &the_blackbox(&m).kind else {
        unreachable!()
    };
    *aliased
}

const ALIAS_DEMO: &str = "module AliasDemo {\n  clock sysclk\n  out fast_clk: bit\n  let u = Pll() { clk_in: sysclk }\n  fast_clk = u.clk_out\n}\n";

#[test]
fn an_alias_equal_to_the_module_name_is_still_aliased() {
    let src = format!(
        "extern module Pll = \"Pll\" {{\n  clock clk_in\n  out clk_out: bit\n}}\n\n{ALIAS_DEMO}"
    );
    assert!(aliased_flag(&src));
}

#[test]
fn an_extern_without_an_alias_is_not_aliased() {
    let src =
        format!("extern module Pll {{\n  clock clk_in\n  out clk_out: bit\n}}\n\n{ALIAS_DEMO}");
    assert!(!aliased_flag(&src));
}

/// `Design::unknown_signals` is a `HashSet`; each new set iterates in its own
/// order. Lowering must not let that reach the net numbers, so lower freshly
/// built designs (a reused set would always give one order).
#[test]
fn net_numbering_does_not_depend_on_hash_order() {
    let lowered = || {
        let mut design = pll_design();
        design.unknown_signals.insert("u_locked".to_string());
        design.wires.push(Signal {
            name: "u_locked".into(),
            width: w(1),
        });
        lower(&design)
            .nets
            .iter()
            .map(|n| n.name.clone())
            .collect::<Vec<_>>()
    };
    let first = lowered();
    for _ in 0..60 {
        assert_eq!(first, lowered(), "net numbering changed between runs");
    }
}
