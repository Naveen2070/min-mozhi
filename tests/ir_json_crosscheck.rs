//! The Yosys JSON backend against the Verilog backend over the whole corpus
//! (`examples/` and `tests/fixtures/extern/`): both netlists are synthesized by
//! Yosys `synth_ice40`, simulated in Icarus with the iCE40 cell models on the
//! same stimulus, and must expose the same ports and produce the same trace.
//! Design: `docs/plan/phase-2-yosys-json-backend.md`, verification part 4.
//! Needs the OSS CAD Suite and Icarus (`REQUIRE_YOSYS=1` makes a missing
//! suite a failure). It synthesizes over 400 netlists and takes about five
//! minutes, so it runs only when `MIMZ_CROSSCHECK` is set (CI sets it).

mod support;

use mimz_core::ir::{CellKind, Module};
use std::path::{Path, PathBuf};
use support::ir_sim::*;

/// Yosys `synth_ice40` over `netlist` (file name selects `read_verilog` or
/// `read_json`); returns the path of the synthesized `synth.v`.
fn synth(tc: &mimz::build::toolchain::Toolchain, dir: &Path, netlist: &str, top: &str) -> PathBuf {
    let read = if netlist.ends_with(".json") {
        "read_json"
    } else {
        "read_verilog"
    };
    let noabc = if mimz::build::toolchain::needs_noabc() {
        " -noabc"
    } else {
        ""
    };
    let out = tc
        .command("yosys")
        .current_dir(dir)
        .args([
            "-q",
            "-p",
            &format!("{read} {netlist}; synth_ice40{noabc} -top {top}; write_verilog -noattr {netlist}.synth.v"),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "yosys on {netlist} failed\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir.join(format!("{netlist}.synth.v"))
}

#[test]
fn json_and_verilog_flows_agree_on_every_corpus_module() {
    if std::env::var_os("MIMZ_CROSSCHECK").is_none() {
        eprintln!("skipping: set MIMZ_CROSSCHECK=1 (about five minutes)");
        return;
    }
    let Some(tc) = support::require_yosys() else {
        return;
    };
    let Some(iv) = support::require_iverilog() else {
        return;
    };
    let cells = tc.yosys_datdir().unwrap().join("ice40").join("cells_sim.v");
    let root = support::repo();
    let mut files: Vec<PathBuf> = Vec::new();
    mimz_files(&root.join("examples"), &mut files);
    mimz_files(&root.join("tests/fixtures/extern"), &mut files);
    files.sort();
    let dir = std::env::temp_dir().join(format!("mimz_json_cross_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (mut checked, mut failures) = (0, Vec::new());
    for path in &files {
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        for (name, module) in lowered_modules(path) {
            let Some(mut m) = module else { continue };
            // A black box has no definition here (its companion `.v` is not read).
            if has_black_box(&m) {
                continue;
            }
            mimz_core::ir::opt::optimize(&mut m);
            let at = format!("{rel}:{name}");
            if let Err(why) = cross_check(&tc, &iv, &cells, &dir, &m) {
                failures.push(format!("{at}: {why}"));
            }
            checked += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(checked > 200, "only {checked} modules were cross-checked");
    assert!(
        failures.is_empty(),
        "{} of {checked} disagree:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn has_black_box(m: &Module) -> bool {
    m.cells
        .iter()
        .any(|c| matches!(c.kind, CellKind::BlackBox { .. }))
}

fn cross_check(
    tc: &mimz::build::toolchain::Toolchain,
    iv: &Path,
    cells: &Path,
    dir: &Path,
    m: &Module,
) -> Result<(), String> {
    let v = mimz_core::backend::verilog::emit(m);
    let j = mimz_core::backend::json::emit(m);
    if v.ports != j.ports {
        return Err("the two netlists name their ports differently".into());
    }
    std::fs::write(dir.join("top.v"), &v.text).unwrap();
    std::fs::write(dir.join("top.json"), &j.text).unwrap();
    let stim = stimulus(m, 8);
    let tb = testbench(&v, &clock_ports(m), &stim);
    let mut traces = Vec::new();
    for netlist in ["top.v", "top.json"] {
        let synthesized = std::panic::catch_unwind(|| synth(tc, dir, netlist, &v.top))
            .map_err(|_| format!("yosys failed on {netlist}"))?;
        let out = run_iverilog(
            iv,
            "cross",
            &[synthesized, cells.to_path_buf()],
            &tb,
            &["-g2012", "-DNO_ICE40_DEFAULT_ASSIGNMENTS"],
        );
        traces.push(icarus_trace(&out, &v));
    }
    if traces[0] != traces[1] {
        return Err("the JSON flow's trace differs from the Verilog flow's".into());
    }
    Ok(())
}
