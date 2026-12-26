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
