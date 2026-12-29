//! GAP-1: ask every consumer of width rules about the same expressions and
//! compare the answers. `width_agreement.tsv` lists where they disagree
//! today; GAP-1 closes when it is empty. After an intended change, run with
//! `MIMZ_UPDATE_AGREEMENT=1` and review the diff.
//! The checker is asked which declared
//! type it accepts, the emitter for `infer_kind`, the simulator for the width
//! of the value `eval` returns, and the IR path for the value it computes.

use std::collections::{BTreeMap, HashMap};

use crate::ast::{Expr, File, ModuleItem, TopItem};
use crate::checker::{self, consteval};
use crate::value::{Resolver, Val};
use crate::width_rules::Kind;
use crate::{elaborate, emit_verilog, ir, lexer, parser, value};

const INPUTS: &[(&str, u32, bool)] = &[
    ("a", 4, false),
    ("b", 4, false),
    ("c", 2, false),
    ("s", 4, true),
    ("t", 6, true),
    ("f", 1, false),
];
const CONSTS: &[(&str, i128)] = &[("K", 5), ("M", -3), ("P", 6)];
const ATOMS: &[&str] = &["a", "b", "c", "s", "t", "f", "0", "1", "5", "K", "M", "P"];
const BINARY: &[&str] = &[
    "+", "-", "*", "+%", "-%", "*%", "&", "|", "^", "<<", ">>", "==", "<", "&&",
];
/// `{x}` and `{y}` stand for the operands.
const TWO: &[&str] = &[
    "min({x}, {y})",
    "max({x}, {y})",
    "extend(min({x}, {y}), 8)",
    "{{x}, {y}}",
    "if f {{x}} else {{y}}",
    "match c {\n    0 => {x}\n    _ => {y}\n  }",
];
const ONE: &[&str] = &[
    "-{x}",
    "~{x}",
    "!{x}",
    "&{x}",
    "|{x}",
    "^{x}",
    "extend({x}, 8)",
    "extend({x}, 4)",
    "trunc({x}, 1)",
    "abs(signed({x}))",
    "extend(abs({x}), 8)",
    "trunc({x}, 2)",
    "signed({x})",
    "unsigned({x})",
    "abs({x})",
    "nand({x})",
    "nor({x})",
    "xnor({x})",
    "{2{{x}}}",
    "({x})[2:1]",
    "({x})[1]",
];

/// `if`/`match` over constants, nested in an arm. The sample above found these
/// and can lose them again when its shapes change.
const PINNED: &[&str] = &[
    "if f {(if f {K} else {P})} else {s}",
    "if f {(if f {0} else {1})} else {b}",
    "if f {(if f {P} else {0})} else {a}",
    "if f {s} else {(if f {0} else {K})}",
    "if f {a} else {(match c {\n    0 => 1\n    _ => 9\n  })}",
    "match c {\n    0 => (if f {0} else {K})\n    _ => a\n  }",
    "match c {\n    0 => (match c {\n    0 => 0\n    _ => 1\n  })\n    _ => t\n  }",
    "match c {\n    0 => (if f {M} else {0})\n    1 => (if f {P} else {1})\n    _ => s\n  }",
    "~(if f {(if f {0} else {1})} else {b})",
    "{if f {(if f {P} else {0})} else {a}, c}",
    "if f {(if f {0} else {K})} else {(if f {1} else {P})}",
];

fn two(template: &str, x: &str, y: &str) -> String {
    // `{{x}, {y}}` is a literal brace around each operand.
    template
        .replace("{x}", "\u{1}")
        .replace("{y}", y)
        .replace('\u{1}', x)
}

fn source(out: Kind, rhs: &str) -> String {
    let ty = |w: u32, signed: bool| format!("{}[{w}]", if signed { "signed" } else { "bits" });
    let mut s = String::from("module M(P: int = 6) {\n  const K: int = 5\n  const M: int = -3\n");
    for (n, w, sg) in INPUTS {
        s += &format!("  in {n}: {}\n", ty(*w, *sg));
    }
    s += &format!("  out y: {}\n  y = {rhs}\n}}\n", ty(out.width, out.signed));
    s
}

fn parse(src: &str) -> Option<File> {
    parser::parse(lexer::lex(src).ok()?).ok()
}

fn accepts(out: Kind, rhs: &str) -> Option<File> {
    let file = parse(&source(out, rhs))?;
    checker::check(std::slice::from_ref(&file)).ok()?;
    Some(file)
}

/// The one declared type the checker accepts for `rhs`. None when it accepts
/// none, or more than one (a constant fits any width). `guesses` only save time.
fn checker_kind(rhs: &str, guesses: &[Kind]) -> Option<Kind> {
    let ok = |width, signed| accepts(Kind { width, signed }, rhs).is_some();
    let k = guesses
        .iter()
        .copied()
        .find(|k| ok(k.width, k.signed))
        .or_else(|| {
            (1..=48)
                .flat_map(|width| [false, true].map(|signed| Kind { width, signed }))
                .find(|k| ok(k.width, k.signed))
        })?;
    (!ok(k.width + 1, k.signed) && !ok(k.width, !k.signed)).then_some(k)
}

fn drive(file: &File) -> &Expr {
    file.items
        .iter()
        .find_map(|i| match i {
            TopItem::Module(m) => m.items.iter().find_map(|i| match i {
                ModuleItem::Drive { rhs, .. } => Some(rhs),
                _ => None,
            }),
            _ => None,
        })
        .expect("the module drives y")
}

fn emitter_kind(e: &Expr) -> Option<Kind> {
    let decls: HashMap<String, Kind> = INPUTS
        .iter()
        .map(|&(n, width, signed)| (n.to_string(), Kind { width, signed }))
        .collect();
    let env: consteval::Env = CONSTS
        .iter()
        .map(|&(n, v)| (n.to_string(), consteval::ConstVal::from_i128(v)))
        .collect();
    emit_verilog::infer_kind_for_agreement(e, &decls, &env)
}

struct Inputs {
    values: BTreeMap<String, Val>,
    ints: BTreeMap<String, i128>,
}

impl Resolver for Inputs {
    fn signal(&mut self, name: &str) -> Result<Val, String> {
        match self.values.get(name) {
            Some(v) => Ok(v.clone()),
            None => self
                .ints
                .get(name)
                .map(|&v| Val::from_int(v))
                .ok_or_else(|| format!("no `{name}`")),
        }
    }
    fn ints(&self) -> &BTreeMap<String, i128> {
        &self.ints
    }
}

fn inputs(seed: u128) -> Inputs {
    let values = INPUTS
        .iter()
        .enumerate()
        .map(|(i, &(n, w, sg))| {
            let raw = match seed {
                0 => 0,
                1 => (1 << w) - 1,
                _ => (seed * (2 * i as u128 + 3)) & ((1 << w) - 1),
            };
            (n.to_string(), Val::new(raw, w, sg))
        })
        .collect();
    let ints = CONSTS.iter().map(|&(n, v)| (n.to_string(), v)).collect();
    Inputs { values, ints }
}

/// The IR path's value of `y` against the simulator's, or why it has none.
fn ir_differs(file: &File, out: Kind, e: &Expr) -> Result<(), String> {
    let params = BTreeMap::new();
    let design = elaborate::elaborate(file, Some("M"), &params).map_err(|d| d.msg.clone())?;
    let module =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ir::lower::lower(&design)))
            .map_err(|_| "ir::lower panicked".to_string())?;
    if let Some(err) = ir::validate::validate(&module).first() {
        return Err(format!("ir::validate: {err:?}"));
    }
    // `ir::exec` holds a net in 128 bits, so a wider one is only validated.
    let mut pins = module.cells.iter().flat_map(|c| c.pins.values());
    if pins.any(|p| p.width() > 128) {
        return Ok(());
    }
    for seed in [0, 1, 7, 11, 29] {
        let mut sim = inputs(seed);
        let want = value::eval(&mut sim, e).map_err(|d| d.msg.clone())?;
        let want = value::resize_to_width(want, out.width, out.signed).masked();
        let mut ex = ir::exec::Executor::new(&module);
        for (name, ..) in INPUTS {
            if module.ports.iter().any(|(n, ..)| n == name) {
                ex.set_input(name, sim.values[*name].clone());
            }
        }
        ex.tick();
        let got = ex.get_output("y").masked();
        if got != want {
            return Err(format!("value: ir {got}, sim {want} (seed {seed})"));
        }
    }
    Ok(())
}

fn expressions() -> Vec<String> {
    let mut depth1 = Vec::new();
    for x in ATOMS {
        for t in ONE {
            depth1.push(t.replace("{x}", x));
        }
        for y in ATOMS {
            for op in BINARY {
                depth1.push(format!("{x} {op} {y}"));
            }
            for t in TWO {
                depth1.push(two(t, x, y));
            }
        }
    }
    // Depth 2 is too big to enumerate: a fixed sample of it.
    let mut state = 0x6A61_u64;
    let mut pick = |n: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        ((state >> 33) as usize) % n
    };
    let mut all = depth1.clone();
    all.extend(PINNED.iter().map(|e| e.to_string()));
    for _ in 0..6000 {
        let x = format!("({})", depth1[pick(depth1.len())]);
        let y = ATOMS[pick(ATOMS.len())];
        all.push(match pick(4) {
            0 => ONE[pick(ONE.len())].replace("{x}", &x),
            1 => format!("{x} {} {y}", BINARY[pick(BINARY.len())]),
            2 => format!("{y} {} {x}", BINARY[pick(BINARY.len())]),
            _ => two(TWO[pick(TWO.len())], &x, y),
        });
    }
    all
}

fn mentions_a_signal(rhs: &str) -> bool {
    rhs.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| w != "f" && INPUTS.iter().any(|(n, ..)| *n == w))
}

/// The expression's AST, taken from a module the checker need not accept.
fn guess(rhs: &str) -> Vec<Kind> {
    let any = Kind {
        width: 1,
        signed: false,
    };
    let Some(file) = parse(&source(any, rhs)) else {
        return Vec::new();
    };
    let e = drive(&file);
    let sim = value::eval(&mut inputs(7), e).ok().map(|v| Kind {
        width: v.width,
        signed: v.signed,
    });
    [sim, emitter_kind(e)].into_iter().flatten().collect()
}

/// The number compared and the disagreement lines among `exprs`.
fn compare(exprs: &[String]) -> (usize, Vec<String>) {
    let mut report = Vec::new();
    let mut compared = 0;
    let show = |k: Kind| format!("{}{}", if k.signed { "s" } else { "u" }, k.width);
    for rhs in exprs {
        // Constant expressions fit any width, so there is nothing to compare.
        if !mentions_a_signal(rhs) {
            continue;
        }
        let Some(k) = checker_kind(rhs, &guess(rhs)) else {
            continue;
        };
        compared += 1;
        let file = accepts(k, rhs).expect("accepted a moment ago");
        let e = drive(&file);
        let flat = rhs.replace('\n', ";");
        match emitter_kind(e) {
            Some(got) if got == k => {}
            Some(got) => report.push(format!("emit\t{flat}\t{} {}", show(k), show(got))),
            None => report.push(format!("emit\t{flat}\t{} none", show(k))),
        }
        match value::eval(&mut inputs(7), e) {
            Ok(v) if v.width == k.width && v.signed == k.signed => {}
            Ok(v) => {
                let got = Kind {
                    width: v.width,
                    signed: v.signed,
                };
                report.push(format!("sim\t{flat}\t{} {}", show(k), show(got)));
            }
            Err(_) => report.push(format!("sim\t{flat}\t{} error", show(k))),
        }
        let guarded = std::panic::AssertUnwindSafe(|| ir_differs(&file, k, e));
        let ir = std::panic::catch_unwind(guarded).unwrap_or_else(|_| Err("panic".into()));
        if let Err(why) = ir {
            // The first word is stable; the rest names nets and values.
            let why = why.split([' ', ':']).next().unwrap_or("?");
            report.push(format!("ir\t{flat}\t{why}"));
        }
    }
    (compared, report)
}

/// `compare` over every expression, spread across the cores.
fn disagreements() -> (usize, String) {
    let exprs = expressions();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let parts: Vec<(usize, Vec<String>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = exprs
            .chunks(exprs.len().div_ceil(threads))
            .map(|chunk| scope.spawn(move || compare(chunk)))
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect()
    });
    let compared = parts.iter().map(|p| p.0).sum();
    let mut report: Vec<String> = parts.into_iter().flat_map(|p| p.1).collect();
    report.sort();
    report.dedup();
    (compared, report.join("\n") + "\n")
}

#[test]
fn the_width_disagreements_are_the_recorded_ones() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/width_agreement.tsv");
    let (compared, got) = disagreements();
    assert!(compared > 2000, "only {compared} expressions compared");
    if std::env::var_os("MIMZ_UPDATE_AGREEMENT").is_some() {
        std::fs::write(path, &got).unwrap();
    }
    let want = std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let new: Vec<&str> = got
        .lines()
        .filter(|l| !want.lines().any(|w| w == *l))
        .collect();
    let gone: Vec<&str> = want
        .lines()
        .filter(|l| !got.lines().any(|g| g == *l))
        .collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "width agreement changed.\nnew: {new:#?}\ngone: {gone:#?}"
    );
}
