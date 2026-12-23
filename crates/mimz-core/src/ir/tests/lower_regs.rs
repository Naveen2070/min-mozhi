use super::{ident, w};
use crate::ast::{Dir, Edge, Ident, LValue, SeqStmt};
use crate::checker::consteval::ConstVal;
use crate::elaborate::{Design, Process, Reg, Signal, elaborate};
use crate::ir::{Cell, CellKind, Module, lower};
use crate::span::Span;
use std::collections::BTreeMap;

fn lvalue(name: &str) -> LValue {
    LValue {
        base: Ident {
            name: name.to_string(),
            span: Span::default(),
        },
        index: None,
        span: Span::default(),
    }
}

fn find_port<'a>(module: &'a Module, name: &str) -> &'a crate::ir::Bits {
    &module
        .ports
        .iter()
        .find(|(n, ..)| n == name)
        .expect("port")
        .1
}

fn find_dff(module: &Module) -> &Cell {
    let dffs: Vec<&Cell> = module
        .cells
        .iter()
        .filter(|c| matches!(c.kind, CellKind::Dff { .. }))
        .collect();
    assert_eq!(dffs.len(), 1, "expected exactly one Dff cell");
    dffs[0]
}

/// Base design shared by both tests: one 8-bit input "d", a 1-bit clock
/// "clk", and a register "q" driven by an `on rise(clk)` block assigning
/// `q <- d`. Callers customize `regs[0].reset` and `resets`.
pub(super) fn reg_design() -> Design {
    Design {
        module: "regger".to_string(),
        consts: BTreeMap::new(),
        inputs: vec![
            Signal {
                name: "d".into(),
                width: w(8),
            },
            Signal {
                name: "clk".into(),
                width: w(1),
            },
        ],
        outputs: vec![],
        wires: vec![],
        regs: vec![Reg {
            name: "q".into(),
            width: w(8),
            reset: ConstVal {
                bits: crate::bits::Bits::Small(0),
                width: 8,
                signed: false,
            },
            clock: "clk".into(),
            edge: Edge::Rise,
            reset_by: None,
        }],
        mems: vec![],
        comb: BTreeMap::new(),
        procs: vec![Process {
            reset: None,
            clock: "clk".into(),
            edge: Edge::Rise,
            body: vec![SeqStmt::Assign {
                lhs: lvalue("q"),
                rhs: ident("d"),
            }],
        }],
        clocks: vec!["clk".into()],
        resets: vec![],
        funcs: Default::default(),
        unknown_signals: Default::default(),
        extern_instances: vec![],
        asserts: vec![],
        covers: vec![],
    }
}

#[test]
fn lowers_a_register_with_no_reset_to_a_dff_cell() {
    let design = reg_design();
    let module = lower(&design);

    let dff = find_dff(&module);
    let CellKind::Dff { clock, edge } = &dff.kind else {
        unreachable!()
    };
    assert_eq!(*edge, Edge::Rise);

    let clk_bits = find_port(&module, "clk");
    assert_eq!(clk_bits.width(), 1);
    assert_eq!(*clock, clk_bits.nets[0]);

    assert_eq!(dff.pins["q"].width(), 8);

    let d_bits = find_port(&module, "d");
    assert_eq!(
        dff.pins["d"], *d_bits,
        "d input feeds the Dff directly (no reset mux)"
    );
}

#[test]
fn lowers_a_register_with_synchronous_reset_to_a_muxed_dff() {
    let mut design = reg_design();
    design.resets = vec!["rst".to_string()];
    design.regs[0].reset_by = Some(crate::elaborate::RegReset {
        signal: "rst".into(),
        is_async: false,
    });
    design.inputs.push(Signal {
        name: "rst".into(),
        width: w(1),
    });
    design.regs[0].reset = ConstVal {
        bits: crate::bits::Bits::Small(5),
        width: 8,
        signed: false,
    };
    let module = lower(&design);

    let dff = find_dff(&module);
    let mux_cells: Vec<&Cell> = module
        .cells
        .iter()
        .filter(|c| c.kind == CellKind::Mux)
        .collect();
    assert_eq!(mux_cells.len(), 1);
    let mux = mux_cells[0];
    assert_eq!(
        mux.pins["out"], dff.pins["d"],
        "the mux feeds the Dff's d pin"
    );

    let rst_bits = find_port(&module, "rst");
    assert_eq!(mux.pins["sel"], *rst_bits);

    let d_bits = find_port(&module, "d");
    assert_eq!(mux.pins["b"], *d_bits, "b is the process-body result");

    let const_cells: Vec<&Cell> = module
        .cells
        .iter()
        .filter(|c| matches!(c.kind, CellKind::Const { .. }))
        .collect();
    let reset_const = const_cells
        .iter()
        .find(|c| c.pins["out"] == mux.pins["a"])
        .expect("mux's `a` traces to a Const cell (the folded reset value)");
    let CellKind::Const { value } = &reset_const.kind else {
        unreachable!()
    };
    assert_eq!(value.bits, crate::bits::Bits::Small(5));
}

/// Regression: `lower_seq_stmts` walks the WHOLE process body once per
/// register, so a second register assigned in only one branch of an `if`
/// used to leak its name into `then_env` during the *first* register's walk
/// — and the branch merge's `env[&name]` then panicked on a key that was
/// never pre-seeded. Both `Default` and `Assign` now only track names the
/// caller pre-seeded.
#[test]
fn a_second_register_assigned_only_inside_an_if_does_not_disturb_the_first() {
    let mut design = reg_design();
    design.inputs.push(Signal {
        name: "en".into(),
        width: w(1),
    });
    let b = Reg {
        name: "qb".into(),
        ..design.regs[0].clone()
    };
    design.regs.push(b);
    design.procs[0].body = vec![
        SeqStmt::Assign {
            lhs: lvalue("q"),
            rhs: ident("d"),
        },
        SeqStmt::If {
            cond: ident("en"),
            then: vec![SeqStmt::Assign {
                lhs: lvalue("qb"),
                rhs: ident("d"),
            }],
            els: None,
        },
    ];

    let module = lower(&design); // must not panic

    let dffs: Vec<&Cell> = module
        .cells
        .iter()
        .filter(|c| matches!(c.kind, CellKind::Dff { .. }))
        .collect();
    assert_eq!(dffs.len(), 2);
    let q_dff = dffs
        .iter()
        .find(|c| module.nets[c.pins["q"].nets[0].0 as usize].name.as_deref() == Some("q"))
        .expect("one Dff drives `q`");
    assert_eq!(
        q_dff.pins["d"],
        *find_port(&module, "d"),
        "`q`'s D input is plain `d` — unaffected by `qb`'s conditional assign"
    );
}

#[test]
fn lowers_default_seq_stmt_to_a_const_driven_dff() {
    let mut design = reg_design();
    // Replace the process body with a bare `default q <- 0` and no
    // conditional assign at all (D-DEFAULT-3 coverage: Default must not be
    // silently dropped).
    design.procs[0].body = vec![SeqStmt::Default {
        name: Ident {
            name: "q".to_string(),
            span: Span::default(),
        },
        val: crate::ast::Expr {
            kind: crate::ast::ExprKind::Int {
                value: crate::bits::Bits::Small(0),
                raw: "0".to_string(),
            },
            span: Span::default(),
        },
        span: Span::default(),
    }];
    let module = lower(&design);

    let dff = find_dff(&module);
    let const_cells: Vec<&Cell> = module
        .cells
        .iter()
        .filter(|c| matches!(c.kind, CellKind::Const { .. }))
        .collect();
    let default_const = const_cells
        .iter()
        .find(|c| c.pins["out"] == dff.pins["d"])
        .expect("Dff's `d` pin traces to a Const cell fed by the `default` statement");
    let CellKind::Const { value } = &default_const.kind else {
        unreachable!()
    };
    assert_eq!(value.bits, crate::bits::Bits::Small(0));
}

/// Regression for Task 17 Finding 1: `lower()` used to panic
/// (`no driver recorded for signal 'clk'`/`'rst'`) on every REAL
/// `elaborate()`-built `Design` with a clock or reset, because
/// `design.clocks`/`design.resets` names were never pre-populated into
/// `ctx.resolved` the way `design.inputs` names are — only masked in every
/// OTHER test in this file because `reg_design()` hand-adds `clk`/`rst` to
/// `design.inputs` itself, something the real elaborator never does (it
/// files clock/reset names under `design.clocks`/`design.resets` only —
/// see `elaborate::module.rs`'s `ModuleItem::Clock`/`ModuleItem::Reset`
/// arms). This test runs the real lex -> parse -> elaborate pipeline
/// (no hand-built `Design`) so a regression here can't hide the same way.
#[test]
fn lowers_a_register_from_a_real_elaborated_design_with_clock_and_reset() {
    let src = "module R {\n  clock clk\n  reset rst\n  out y: bits[8]\n  \
               reg r: bits[8] = 5\n  on rise(clk) { r <- r +% 1 }\n  y = r\n}\n";
    let file = crate::parser::parse(crate::lexer::lex(src).expect("lexes")).expect("parses");
    let design = elaborate(&file, None, &BTreeMap::new()).expect("elaborates");
    assert_eq!(
        design.inputs,
        vec![],
        "clk/rst are NOT in design.inputs — the precondition this bug needed"
    );

    let module = lower(&design); // must not panic

    let (clk_name, clk_bits, clk_dir) = module
        .ports
        .iter()
        .find(|(n, ..)| n == "clk")
        .expect("clk must be a real IR port");
    assert_eq!(clk_bits.width(), 1);
    assert_eq!(*clk_dir, Dir::In);
    let _ = clk_name;

    let (rst_name, rst_bits, rst_dir) = module
        .ports
        .iter()
        .find(|(n, ..)| n == "rst")
        .expect("rst must be a real IR port");
    assert_eq!(rst_bits.width(), 1);
    assert_eq!(*rst_dir, Dir::In);
    let _ = rst_name;

    let dff = find_dff(&module);
    let CellKind::Dff { clock, edge } = &dff.kind else {
        unreachable!()
    };
    assert_eq!(*edge, Edge::Rise);
    assert_eq!(
        *clock, clk_bits.nets[0],
        "the Dff's clock net is clk's own port net"
    );
}

// ---- per-register reset / Adff (synthesis pre-prep Task 1) ----

use super::lower_valid;
use crate::bits::Bits as CBits;
use crate::ir::exec::Executor;
use crate::value::Val;

fn kinds(module: &crate::ir::Module) -> (usize, usize) {
    let dff = module
        .cells
        .iter()
        .filter(|c| matches!(c.kind, CellKind::Dff { .. }))
        .count();
    let adff = module
        .cells
        .iter()
        .filter(|c| matches!(c.kind, CellKind::Adff { .. }))
        .count();
    (dff, adff)
}

/// Inputs, one tick, then `q`.
fn step(ex: &mut Executor, rst: u128, d: u128) -> CBits {
    ex.set_input("rst", Val::new(rst, 1, false));
    ex.set_input("d", Val::new(d, 4, false));
    ex.tick();
    ex.get_output("q").bits
}

const ASYNC: &str = "module M {\n  clock clk\n  async reset rst\n  in d: bits[4]\n  out q: bits[4]\n  reg r: bits[4] = 5\n  on rise(clk) {\n    r <- d\n  }\n  q = r\n}\n";

#[test]
fn an_async_reset_register_lowers_to_adff() {
    let module = lower_valid(ASYNC);
    assert_eq!(kinds(&module), (0, 1));
    // No reset mux in front of `d`: the reset lives in the cell.
    assert!(!module.cells.iter().any(|c| c.kind == CellKind::Mux));
    let mut ex = Executor::new(&module);
    assert_eq!(step(&mut ex, 1, 9), CBits::Small(5));
    assert_eq!(step(&mut ex, 0, 9), CBits::Small(9));
}

#[test]
fn a_sync_reset_register_still_lowers_to_mux_and_dff() {
    let module = lower_valid(&ASYNC.replace("async reset", "reset"));
    assert_eq!(kinds(&module), (1, 0));
    let mut ex = Executor::new(&module);
    assert_eq!(step(&mut ex, 1, 9), CBits::Small(5));
    assert_eq!(step(&mut ex, 0, 9), CBits::Small(9));
}

#[test]
fn an_async_reset_on_a_falling_edge_keeps_the_edge() {
    let module = lower_valid(&ASYNC.replace("on rise(clk)", "on fall(clk)"));
    let edge = module.cells.iter().find_map(|c| match &c.kind {
        CellKind::Adff { edge, .. } => Some(*edge),
        _ => None,
    });
    assert_eq!(edge, Some(crate::ast::Edge::Fall));
}

const CHILD: &str = "module Child {\n  clock clk\n  async reset rst\n  in d: bits[4]\n  out q: bits[4]\n  reg r: bits[4] = 5\n  on rise(clk) {\n    r <- d\n  }\n  q = r\n}\n";

/// `src` + elaborate `Top` + lower + validate-clean.
fn lower_top(src: &str) -> crate::ir::Module {
    let file = crate::parser::parse(crate::lexer::lex(src).expect("lexes")).expect("parses");
    crate::checker::check(std::slice::from_ref(&file)).expect("checks clean");
    let design = crate::elaborate::elaborate_project(
        std::slice::from_ref(&file),
        Some("Top"),
        &std::collections::BTreeMap::new(),
    )
    .expect("elaborates");
    let module = crate::ir::lower(&design);
    assert_eq!(crate::ir::validate::validate(&module), Vec::new());
    module
}

#[test]
fn a_child_keeps_its_own_async_reset_under_a_sync_parent() {
    let src = format!(
        "{CHILD}module Top {{\n  clock clk\n  reset rst\n  in d: bits[4]\n  out q: bits[4]\n  out p: bits[4]\n  reg r: bits[4] = 3\n  on rise(clk) {{\n    r <- d\n  }}\n  let c = Child() {{ d: d }}\n  q = c.q\n  p = r\n}}\n"
    );
    let module = lower_top(&src);
    assert_eq!(kinds(&module), (1, 1), "parent sync Dff + child Adff");
}

#[test]
fn a_child_reset_follows_its_connection() {
    // The child's `rst` is wired to the parent's `sys_rst`, not to the
    // parent's first reset `rst`.
    let src = format!(
        "{CHILD}module Top {{\n  clock clk\n  reset rst\n  async reset sys_rst\n  in d: bits[4]\n  out q: bits[4]\n  let c = Child() {{ d: d, rst: sys_rst }}\n  q = c.q\n}}\n"
    );
    let module = lower_top(&src);
    let mut ex = Executor::new(&module);
    ex.set_input("rst", Val::new(0, 1, false));
    ex.set_input("sys_rst", Val::new(1, 1, false));
    ex.set_input("d", Val::new(9, 4, false));
    ex.tick();
    assert_eq!(ex.get_output("q").bits, CBits::Small(5), "reset by sys_rst");
    ex.set_input("rst", Val::new(1, 1, false));
    ex.set_input("sys_rst", Val::new(0, 1, false));
    ex.tick();
    assert_eq!(
        ex.get_output("q").bits,
        CBits::Small(9),
        "parent rst does not reset the child"
    );
}
