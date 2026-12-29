//! `mimz compile`'s Verilog in Icarus against the simulator kernel, on every
//! English example and on `tests/fixtures/ir_sim/`, with random inputs. The
//! emitted testbenches only check what a `test` block writes down, and
//! `ir_vs_sim` never reads the Verilog emitter, so this is the oracle for it.

mod support;

use mimz::sim::kernel::Sim;
use mimz_core::ast::TopItem;
use mimz_core::bits::to_limbs;
use mimz_core::emit_verilog::{ProjectNames, project_names};
use mimz_core::value::Bits;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use support::ir_sim::mimz_files;
use support::{require_iverilog, tool};

const CYCLES: usize = 40;

fn binary(bits: &Bits, width: u32) -> String {
    let limbs = to_limbs(bits, width);
    (0..width as usize)
        .rev()
        .map(|i| {
            if limbs[i / 64] >> (i % 64) & 1 == 1 {
                '1'
            } else {
                '0'
            }
        })
        .collect()
}

/// Compares every module of one file; returns how many were compared.
fn compare(bin: &Path, path: &Path, rel: &str, work: &Path) -> usize {
    let files = mimz::project::load_project(path).unwrap_or_else(|_| panic!("{rel}: load"));
    let asts: Vec<mimz_core::ast::File> = files.iter().map(|f| f.ast.clone()).collect();
    mimz_core::checker::check(&asts).unwrap_or_else(|_| panic!("{rel}: check"));
    let verilog = work.join("design.v");
    let out = support::mimz()
        .arg("compile")
        .arg(path)
        .arg("-o")
        .arg(&verilog)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{rel}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let names = project_names(&asts);
    let modules = asts[0].items.iter().filter_map(|i| match i {
        TopItem::Module(m) => Some(m.name.name.clone()),
        _ => None,
    });
    modules
        .map(|name| {
            let at = format!("{rel}:{name}");
            let design =
                mimz_core::elaborate::elaborate_project(&asts, Some(&name), &Default::default())
                    .unwrap_or_else(|e| panic!("{at}: {}", e.msg));
            usize::from(one(bin, &at, &name, design, &names, &verilog, work))
        })
        .sum()
}

fn one(
    bin: &Path,
    at: &str,
    name: &str,
    design: mimz_core::elaborate::Design,
    names: &ProjectNames,
    verilog: &Path,
    work: &Path,
) -> bool {
    // A black box has no Verilog; one testbench clock drives one edge. A
    // non-ASCII name is transliterated by the emitter.
    let ascii = name.is_ascii()
        && design
            .inputs
            .iter()
            .chain(&design.outputs)
            .all(|s| s.name.is_ascii());
    if !ascii
        || !design.extern_instances.is_empty()
        || design.clocks.len() > 1
        || design.procs.iter().any(|p| p.edge != design.procs[0].edge)
    {
        return false;
    }
    let clock = design.clocks.first().cloned();
    let inputs: Vec<(String, u32)> = design
        .inputs
        .iter()
        .filter(|s| !design.clocks.contains(&s.name))
        .map(|s| (s.name.clone(), s.width.bits))
        .collect();
    let outputs: Vec<(String, u32)> = design
        .outputs
        .iter()
        .map(|s| (s.name.clone(), s.width.bits))
        .collect();
    let resets = design.resets.clone();

    let mut tb = String::from("module tb;\n");
    let mut ports = Vec::new();
    for (n, w) in &inputs {
        writeln!(tb, "  reg [{}:0] {};", w - 1, names.get(n)).unwrap();
    }
    for (n, w) in &outputs {
        writeln!(tb, "  wire [{}:0] {};", w - 1, names.get(n)).unwrap();
    }
    if let Some(c) = &clock {
        writeln!(tb, "  reg {} = 0;", names.get(c)).unwrap();
        ports.push(c.clone());
    }
    ports.extend(inputs.iter().chain(&outputs).map(|(n, _)| n.clone()));
    let conns: Vec<String> = ports
        .iter()
        .map(|p| format!(".{0}({0})", names.get(p)))
        .collect();
    writeln!(
        tb,
        "  {} dut({});\n  initial begin",
        names.get(name),
        conns.join(", ")
    )
    .unwrap();

    let mut sim = Sim::new(design);
    let mut expected = Vec::new();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        state >> 33
    };
    for _ in 0..CYCLES {
        for (n, width) in &inputs {
            let raw = if resets.contains(n) {
                u128::from(next() % 11 == 0)
            } else {
                (u128::from(next()) << 64 | u128::from(next())) & support::mask(*width)
            };
            sim.set(n, Bits::Small(raw)).unwrap();
            writeln!(tb, "    {} = {width}'h{raw:x};", names.get(n)).unwrap();
        }
        // An assertion that fires on these inputs ends both runs here.
        if clock.as_ref().is_some_and(|c| sim.tick(c).is_err()) {
            break;
        }
        // A value the simulator cannot compute fails here: it used to end the
        // run early, which hid BUG-107.
        let line: Vec<String> = outputs
            .iter()
            .map(|(n, w)| match sim.peek(n) {
                Ok(v) => binary(&v, *w),
                Err(e) => panic!("{at}: simulator: {e:?}"),
            })
            .collect();
        expected.push(format!("V {}", line.join(" ")));
        match &clock {
            Some(c) => {
                let c = names.get(c);
                writeln!(tb, "    #1; {c} = 1; #1; {c} = 0; #1;").unwrap()
            }
            None => tb.push_str("    #3;\n"),
        }
        let format = vec!["%b"; outputs.len()].join(" ");
        let shown: Vec<String> = outputs.iter().map(|(n, _)| names.get(n)).collect();
        writeln!(tb, "    $display(\"V {format}\", {});", shown.join(", ")).unwrap();
    }
    tb.push_str("    $finish;\n  end\nendmodule\n");

    let tb_path = work.join("tb.v");
    let vvp = work.join("tb.vvp");
    std::fs::write(&tb_path, tb).unwrap();
    let build = tool(bin, "iverilog")
        .args(["-g2012", "-s", "tb", "-o"])
        .arg(&vvp)
        .arg(&tb_path)
        .arg(verilog)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{at}: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = tool(bin, "vvp")
        .arg(&vvp)
        .current_dir(work)
        .output()
        .unwrap();
    let got: Vec<String> = String::from_utf8_lossy(&run.stdout)
        .lines()
        .filter(|l| l.starts_with("V "))
        .map(str::to_string)
        .collect();
    for (cycle, want) in expected.iter().enumerate() {
        assert_eq!(
            got.get(cycle),
            Some(want),
            "{at}: cycle {cycle}: Verilog disagrees with the simulator (outputs {outputs:?})"
        );
    }
    true
}

fn run(dir: &str) -> usize {
    let Some(bin) = require_iverilog() else {
        return usize::MAX;
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    mimz_files(&root.join(dir), &mut files);
    files.sort();
    let work = std::env::temp_dir().join(format!(
        "mimz_vsim_{}_{}",
        std::process::id(),
        dir.replace('/', "_")
    ));
    std::fs::create_dir_all(&work).unwrap();
    let compared = files
        .iter()
        .map(|p| {
            let rel = p.strip_prefix(&root).unwrap().to_string_lossy();
            compare(&bin, p, &rel.replace('\\', "/"), &work)
        })
        .sum();
    std::fs::remove_dir_all(&work).ok();
    compared
}

#[test]
fn verilog_matches_the_simulator_on_the_regression_designs() {
    assert!(run("tests/fixtures/ir_sim") >= 10);
}

#[test]
fn verilog_matches_the_simulator_on_the_english_examples() {
    // A floor, so a change that starts skipping everything fails.
    assert!(run("examples/english") >= 40);
}

/// Widths over a module parameter are written as text in the Verilog
/// (`emit_verilog/symbolic.rs`), a second statement of the width rules
/// (GAP-26). Each expression here is built in a child and instantiated at
/// several values of the parameter.
mod parameter_widths {
    use super::*;

    /// The first is the default, where the checker's widths are taken.
    const VALUES: &[u32] = &[4, 2, 3, 7, 12];
    const ATOMS: &[&str] = &["a", "b", "s", "t", "c", "f", "1", "K", "M", "W"];
    const ONE: &[&str] = &[
        "~{x}",
        "-{x}",
        "^{x}",
        "signed({x})",
        "unsigned({x})",
        "abs({x})",
        "extend({x}, W + 3)",
        "trunc({x}, W - 1)",
        "trunc({x}, 1)",
        "{2{{x}}}",
        "({x})[W - 1:0]",
        "({x})[W - 1:1]",
        "({x})[W - 1]",
        "({x}) << 2",
        "({x}) >> 1",
        "({x}) << W",
        "({x}) << c",
        "({x}) >> c",
    ];
    const TWO: &[&str] = &[
        "({x}) + ({y})",
        "({x}) - ({y})",
        "({x}) * ({y})",
        "({x}) +% ({y})",
        "({x}) -% ({y})",
        "({x}) *% ({y})",
        "({x}) & ({y})",
        "({x}) ^ ({y})",
        "({x}) < ({y})",
        "({x}) == ({y})",
        "min({x}, {y})",
        "max({x}, {y})",
        "{{x}, {y}}",
        "if f {{x}} else {{y}}",
        "match c {\n    0 => {x}\n    _ => {y}\n  }",
    ];

    /// Found by a larger sample (`MIMZ_PARAM_WIDTH_N=40000`): constants
    /// beside `signed` values (BUG-143, BUG-145).
    const PINNED: &[&str] = &[
        "(s) * ((1) << 2)",
        "((1) == (K)) - (s)",
        "max((1) < (K), s)",
        "((W) < (1)) + (s)",
        "max(s, (W) == (1))",
        "-(W) *% (s)",
        "-(W) -% (s)",
        "(min(s, 1)) >> c",
        "((1) << 2) << W",
        "((1) << W) << 2",
        "((1) << W) - (s)",
        "((1) << W) < (M)",
        "(M) * ((M) >> 1)",
        "((W) == (W)) < (M)",
        "match c {\n    0 => s\n    _ => (K) == (1)\n  }",
        "if f {s} else {(1) < (1)}",
        "if f {s >> 1} else {1}",
        "match c {\n    0 => s >> 1\n    _ => 0\n  }",
        "((s) >> 1) + (t)",
    ];

    fn fill(template: &str, x: &str, y: &str) -> String {
        template
            .replace("{x}", "\u{1}")
            .replace("{y}", y)
            .replace('\u{1}', x)
    }

    /// Every one-operator expression, then `sample` two-operator ones.
    fn expressions(sample: usize) -> Vec<String> {
        let mut flat = Vec::new();
        for x in ATOMS {
            flat.extend(ONE.iter().map(|t| fill(t, x, "")));
            for y in ATOMS {
                flat.extend(TWO.iter().map(|t| fill(t, x, y)));
            }
        }
        let mut state = 0x6A61_u64;
        let mut pick = |n: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            ((state >> 33) as usize) % n
        };
        let mut all = flat.clone();
        all.extend(PINNED.iter().map(|e| e.to_string()));
        for _ in 0..sample {
            let x = flat[pick(flat.len())].clone();
            let y = ATOMS[pick(ATOMS.len())];
            all.push(match pick(3) {
                0 => fill(ONE[pick(ONE.len())], &x, ""),
                1 => fill(TWO[pick(TWO.len())], &x, y),
                _ => fill(TWO[pick(TWO.len())], y, &x),
            });
        }
        all
    }

    fn child(default: u32, out: &str, rhs: &str) -> String {
        format!(
            "module Child(W: int = {default}) {{\n  const K: int = 5\n  const M: int = -3\n  in a: bits[W]\n  \
             in b: bits[W]\n  in s: signed[W]\n  in t: signed[W + 2]\n  in c: bits[2]\n  in f: bit\n  \
             out y: {out}[64]\n  y = extend({rhs}, 64)\n}}\n"
        )
    }

    fn accepted(source: &str) -> bool {
        let Ok(tokens) = mimz_core::lexer::lex(source) else {
            return false;
        };
        let Ok(file) = mimz_core::parser::parse(tokens) else {
            return false;
        };
        mimz_core::checker::check(std::slice::from_ref(&file)).is_ok()
    }

    /// The child's output type, if `check` takes `rhs` at every value.
    fn output_type(rhs: &str) -> Option<&'static str> {
        ["bits", "signed"]
            .into_iter()
            .find(|out| VALUES.iter().all(|&v| accepted(&child(v, out, rhs))))
    }

    fn design(out: &str, rhs: &str) -> String {
        let mut src = child(VALUES[0], out, rhs);
        src += "module Top {\n";
        for w in VALUES {
            src += &format!(
                "  in a{w}: bits[{w}]\n  in b{w}: bits[{w}]\n  in s{w}: signed[{w}]\n  in t{w}: signed[{}]\n  \
                 in c{w}: bits[2]\n  in f{w}: bit\n  out y{w}: {out}[64]\n",
                w + 2
            );
        }
        for w in VALUES {
            src += &format!(
                "  let u{w} = Child(W: {w}) {{ a: a{w}, b: b{w}, s: s{w}, t: t{w}, c: c{w}, f: f{w} }}\n  \
                 y{w} = u{w}.y\n"
            );
        }
        src + "}\n"
    }

    #[test]
    fn parameter_sized_verilog_matches_the_simulator() {
        let Some(bin) = require_iverilog() else {
            return;
        };
        let sample = std::env::var("MIMZ_PARAM_WIDTH_N")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(300);
        let cases: Vec<(String, &str)> = expressions(sample)
            .into_iter()
            .filter_map(|e| output_type(&e).map(|out| (e, out)))
            .collect();
        assert!(cases.len() > 300, "only {} expressions", cases.len());
        let root = std::env::temp_dir().join(format!("mimz_pwidth_{}", std::process::id()));
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let failures: Vec<String> = std::thread::scope(|scope| {
            let workers: Vec<_> = cases
                .chunks(cases.len().div_ceil(threads))
                .enumerate()
                .map(|(i, chunk)| {
                    let (bin, work) = (&bin, root.join(i.to_string()));
                    scope.spawn(move || {
                        std::fs::create_dir_all(&work).unwrap();
                        let path = work.join("p.mimz");
                        let mut failed = Vec::new();
                        for (rhs, out) in chunk {
                            std::fs::write(&path, design(out, rhs)).unwrap();
                            let run = std::panic::AssertUnwindSafe(|| {
                                compare(bin, &path, "p.mimz", &work)
                            });
                            if std::panic::catch_unwind(run).is_err() {
                                failed.push(rhs.replace('\n', ";"));
                            }
                        }
                        failed
                    })
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|w| w.join().unwrap())
                .collect()
        });
        std::fs::remove_dir_all(&root).ok();
        assert!(
            failures.is_empty(),
            "{} of {} expressions disagree:\n{}",
            failures.len(),
            cases.len(),
            failures.join("\n")
        );
    }

    /// Two widths of one enum in one design (BUG-147): construction with
    /// signals and literals, `match` bindings, `encoding`, and a register.
    const ENUMS: &str = "module M(W: int = 4) {\n  \
        enum P { X(v: bits[W]), Y(s: signed[W + 1], f: bit), Z }\n  \
        clock clk\n  reset rst\n  in a: bits[W]\n  in s: signed[W + 1]\n  in sel: bits[2]\n  \
        out enc: bits[2 * W + 8]\n  out lit: bits[2 * W + 8]\n  out back: bits[W]\n  \
        out sb: signed[W + 1]\n  out held: bits[2 * W + 8]\n  \
        out cmp: bit\n  out sum: signed[W + 2]\n  out half: signed[W + 1]\n  \
        out wide: signed[2 * W + 8]\n  out low: bits[W]\n  \
        wire p: P = match sel {\n    0 => P.X(a)\n    1 => P.Y(s, 1)\n    \
        2 => P.Y(-3, 0)\n    _ => P.Z\n  }\n  wire q: P = P.X(5)\n  reg r: P = P.Z\n  \
        on rise(clk) {\n    r <- p\n  }\n  \
        enc = extend(encoding(p), 2 * W + 8)\n  lit = extend(encoding(q), 2 * W + 8)\n  \
        held = extend(encoding(r), 2 * W + 8)\n  \
        sb = match p {\n    P.Y(t, f) => t\n    _ => 0\n  }\n  \
        cmp = match p {\n    P.Y(t, f) => if t < s { 1 } else { 0 }\n    _ => 0\n  }\n  \
        sum = match p {\n    P.Y(t, f) => t + s\n    _ => 0\n  }\n  \
        half = match p {\n    P.Y(t, f) => t >> 1\n    _ => 0\n  }\n  \
        wide = match p {\n    P.Y(t, f) => extend(min(t, s), 2 * W + 8)\n    _ => 0\n  }\n  \
        low = match p {\n    P.Y(t, f) => trunc(unsigned(t), W)\n    P.X(v) => v\n    \
        _ => 0\n  }\n  \
        back = match p {\n    P.X(v) => v\n    P.Y(t, f) => if f { a } else { 0 }\n    \
        _ => 0\n  }\n}\n";

    #[test]
    fn parameter_sized_enums_match_the_simulator() {
        let Some(bin) = require_iverilog() else {
            return;
        };
        let mut src =
            format!("{ENUMS}module Top {{\n  clock clk\n  reset rst\n  in sel: bits[2]\n");
        let mut body = String::new();
        for w in [4_u32, 3, 9] {
            let out = 2 * w + 8;
            src += &format!(
                "  in a{w}: bits[{w}]\n  in s{w}: signed[{}]\n  out enc{w}: bits[{out}]\n  \
                 out lit{w}: bits[{out}]\n  out back{w}: bits[{w}]\n  \
                 out sb{w}: signed[{}]\n  out held{w}: bits[{out}]\n  \
                 out cmp{w}: bit\n  out sum{w}: signed[{}]\n  out half{w}: signed[{}]\n  \
                 out wide{w}: signed[{out}]\n  out low{w}: bits[{w}]\n",
                w + 1,
                w + 1,
                w + 2,
                w + 1
            );
            body += &format!(
                "  let u{w} = M(W: {w}) {{ clk: clk, rst: rst, a: a{w}, s: s{w}, sel: sel }}\n"
            );
            for port in [
                "enc", "lit", "back", "sb", "held", "cmp", "sum", "half", "wide", "low",
            ] {
                body += &format!("  {port}{w} = u{w}.{port}\n");
            }
        }
        let work = std::env::temp_dir().join(format!("mimz_penum_{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        let path = work.join("p.mimz");
        std::fs::write(&path, format!("{src}{body}}}\n")).unwrap();
        compare(&bin, &path, "p.mimz", &work);
        std::fs::remove_dir_all(&work).ok();
    }
}
