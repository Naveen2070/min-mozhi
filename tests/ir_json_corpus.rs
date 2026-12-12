//! The Yosys JSON backend over the whole corpus (`examples/` and
//! `tests/fixtures/extern/`, the set `ir_verilog_diff.rs` walks): every module
//! emits well-formed JSON, and Yosys reads it and passes `check -assert`.
//! Design: `docs/plan/phase-2-yosys-json-backend.md`, verification parts 1 and 2.

mod support;

use mimz_core::backend::json::emit;
use mimz_core::ir::{CellKind, Module};
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;
use support::ir_sim::*;

/// Every lowered, optimized corpus module with its `file:module` label.
fn corpus() -> Vec<(String, Module)> {
    let root = support::repo();
    let mut files: Vec<PathBuf> = Vec::new();
    mimz_files(&root.join("examples"), &mut files);
    mimz_files(&root.join("tests/fixtures/extern"), &mut files);
    files.sort();
    let mut out = Vec::new();
    for path in &files {
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        for (name, module) in lowered_modules(path) {
            if let Some(mut m) = module {
                mimz_core::ir::opt::optimize(&mut m);
                out.push((format!("{rel}:{name}"), m));
            }
        }
    }
    out
}

/// A connection's bits: constants and net ids.
fn bits(v: &Value) -> Vec<Value> {
    v.as_array().expect("a bit list").clone()
}

/// The structural rules a netlist must satisfy: every net id is a port input
/// bit or driven by exactly one cell output, and every constant is `"0"`/`"1"`.
fn check_netlist(at: &str, doc: &Value) {
    let m = doc["modules"].as_object().unwrap().values().next().unwrap();
    let mut driven: HashSet<i64> = HashSet::new();
    for p in m["ports"].as_object().unwrap().values() {
        if p["direction"] == "input" {
            for b in bits(&p["bits"]) {
                driven.insert(b.as_i64().unwrap_or_else(|| panic!("{at}: input bit {b}")));
            }
        }
    }
    let cells = m["cells"].as_object().unwrap();
    for (name, c) in cells {
        for (pin, dir) in c["port_directions"].as_object().unwrap() {
            if dir == "output" {
                for b in bits(&c["connections"][pin]) {
                    let id = b
                        .as_i64()
                        .unwrap_or_else(|| panic!("{at}: {name}.{pin} drives {b}"));
                    assert!(
                        driven.insert(id),
                        "{at}: net {id} has two drivers ({name}.{pin})"
                    );
                }
            }
        }
    }
    // `"x"` is only the undefined clock of an asynchronous memory read port.
    let known = |at: &str, what: &str, b: &Value| match b {
        Value::String(s) if s == "x" => {
            assert!(what.ends_with(".RD_CLK"), "{at}: {what} is undefined");
        }
        Value::String(s) => assert!(s == "0" || s == "1", "{at}: {what} constant {s}"),
        Value::Number(n) => assert!(
            driven.contains(&n.as_i64().unwrap()),
            "{at}: {what} reads undriven net {n}"
        ),
        other => panic!("{at}: {what} bit {other}"),
    };
    for (name, c) in cells {
        for (pin, dir) in c["port_directions"].as_object().unwrap() {
            if dir == "input" {
                for b in bits(&c["connections"][pin]) {
                    known(at, &format!("{name}.{pin}"), &b);
                }
            }
        }
    }
    for (pname, p) in m["ports"].as_object().unwrap() {
        if p["direction"] == "output" {
            for b in bits(&p["bits"]) {
                known(at, &format!("port {pname}"), &b);
            }
        }
    }
}

#[test]
fn every_corpus_module_emits_well_formed_json() {
    let all = corpus();
    assert!(all.len() > 200, "corpus shrank to {}", all.len());
    for (at, m) in &all {
        let text = emit(m).text;
        let doc: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{at}: {e}"));
        check_netlist(at, &doc);
    }
}

/// `yosys` on PATH or in the OSS CAD Suite; `None` skips unless `REQUIRE_YOSYS`.
fn yosys() -> Option<mimz::build::toolchain::Toolchain> {
    let tc = mimz::build::toolchain::Toolchain::discover(None);
    if tc.find("yosys").is_some() {
        return Some(tc);
    }
    assert!(
        std::env::var("REQUIRE_YOSYS").is_err(),
        "REQUIRE_YOSYS is set but yosys was not found (set MIMZ_OSS_CAD; docs/BUILD.md)"
    );
    eprintln!("skipping: yosys not found");
    None
}

#[test]
fn yosys_reads_every_corpus_module_and_passes_check() {
    let Some(tc) = yosys() else { return };
    let dir = std::env::temp_dir().join(format!("mimz_json_corpus_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut checked = 0;
    let mut failures = Vec::new();
    for (at, m) in corpus() {
        // A black box has no definition here (its companion `.v` is not read),
        // so Yosys cannot check it; the structural test above still covers it.
        if m.cells
            .iter()
            .any(|c| matches!(c.kind, CellKind::BlackBox { .. }))
        {
            continue;
        }
        let e = emit(&m);
        let file = dir.join("n.json");
        std::fs::write(&file, &e.text).unwrap();
        let out = tc
            .command("yosys")
            .current_dir(&dir)
            .args([
                "-q",
                "-p",
                &format!("read_json n.json; hierarchy -top {}; check -assert", e.top),
            ])
            .output()
            .unwrap();
        if !out.status.success() {
            failures.push(format!("{at}\n{}", String::from_utf8_lossy(&out.stderr)));
        }
        checked += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(checked > 200, "only {checked} modules reached Yosys");
    assert!(
        failures.is_empty(),
        "{} failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
