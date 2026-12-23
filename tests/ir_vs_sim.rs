//! `ir::lower` + `ir::exec` against the simulator kernel, on every example and
//! on `tests/fixtures/ir_sim/`. Every other IR test compares one IR backend
//! with another, so a lowering bug that all of them share passes; this one has
//! an oracle that never touches the IR.

mod support;

use mimz::sim::kernel::Sim;
use mimz_core::ast::Dir;
use mimz_core::ir::exec::Executor;
use mimz_core::value::{Bits, Val};
use std::path::{Path, PathBuf};
use support::ir_sim::mimz_files;

const CYCLES: u64 = 40;

/// Why a module is not compared, or `None` once it has been and agrees.
fn compare(path: &Path, rel: &str) -> Vec<(String, Option<&'static str>)> {
    let files = mimz::project::load_project(path).unwrap_or_else(|_| panic!("{rel}: load"));
    let asts: Vec<mimz_core::ast::File> = files.iter().map(|f| f.ast.clone()).collect();
    mimz_core::checker::check(&asts).unwrap_or_else(|_| panic!("{rel}: check"));
    let names = asts[0].items.iter().filter_map(|i| match i {
        mimz_core::ast::TopItem::Module(m) => Some(m.name.name.clone()),
        _ => None,
    });
    names
        .map(|name| {
            let at = format!("{rel}:{name}");
            let design =
                mimz_core::elaborate::elaborate_project(&asts, Some(&name), &Default::default())
                    .unwrap_or_else(|e| panic!("{at}: {}", e.msg));
            let skip = one(&at, design);
            (at, skip)
        })
        .collect()
}

fn one(at: &str, design: mimz_core::elaborate::Design) -> Option<&'static str> {
    if !design.extern_instances.is_empty() {
        return Some("extern module");
    }
    if design.clocks.len() > 1 {
        return Some("more than one clock");
    }
    // `ir::exec::tick` advances every register once, whatever its edge.
    if design.procs.iter().any(|p| p.edge != design.procs[0].edge) {
        return Some("both clock edges");
    }
    let module = mimz_core::ir::lower(&design);
    let errors = mimz_core::ir::validate::validate(&module);
    assert!(errors.is_empty(), "{at}: {errors:?}");

    let clock = design.clocks.first().cloned();
    let resets = design.resets.clone();
    let inputs: Vec<(String, u32)> = design
        .inputs
        .iter()
        .filter(|s| !design.clocks.contains(&s.name) && !resets.contains(&s.name))
        .map(|s| (s.name.clone(), s.width.bits))
        .collect();
    let outputs: Vec<String> = module
        .ports
        .iter()
        .filter(|(_, _, d)| *d == Dir::Out)
        .map(|(n, _, _)| n.clone())
        .collect();
    let mut sim = Sim::new(design);
    let mut ex = Executor::new(&module);
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        state >> 33
    };
    for cycle in 0..CYCLES {
        for (name, width) in &inputs {
            let raw = (u128::from(next()) << 64 | u128::from(next())) & support::mask(*width);
            sim.set(name, Bits::Small(raw)).unwrap();
            ex.set_input(name, Val::new(raw, *width, false));
        }
        for name in &resets {
            // Now and again, and not necessarily first: power-on values count.
            let high = u128::from(next() % 11 == 0);
            sim.set(name, Bits::Small(high)).unwrap();
            ex.set_input(name, Val::new(high, 1, false));
        }
        if let Some(clock) = &clock {
            sim.tick(clock).unwrap();
        }
        ex.tick();
        for name in &outputs {
            let want = sim.peek(name).unwrap_or_else(|e| panic!("{at}: {}", e.msg));
            let got = ex.get_output(name);
            assert_eq!(
                got.bits, want,
                "{at}: cycle {cycle}: `{name}`: IR disagrees with the simulator"
            );
        }
    }
    None
}

fn run(dirs: &[&str]) -> Vec<(String, Option<&'static str>)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in dirs {
        mimz_files(&root.join(dir), &mut files);
    }
    files.sort();
    files
        .iter()
        .flat_map(|p| {
            let rel = p.strip_prefix(&root).unwrap().to_string_lossy();
            compare(p, &rel.replace('\\', "/"))
        })
        .collect()
}

#[test]
fn ir_matches_the_simulator_on_the_regression_designs() {
    let skipped: Vec<_> = run(&["tests/fixtures/ir_sim"])
        .into_iter()
        .filter(|(_, why)| why.is_some())
        .collect();
    assert!(
        skipped.is_empty(),
        "nothing here may be skipped: {skipped:?}"
    );
}

#[test]
fn ir_matches_the_simulator_on_every_example() {
    let all = run(&["examples"]);
    let compared = all.iter().filter(|(_, why)| why.is_none()).count();
    let skipped: Vec<_> = all.iter().filter(|(_, why)| why.is_some()).collect();
    // A floor, so a change that starts skipping everything fails.
    assert!(
        compared >= 180,
        "only {compared} compared; skipped {skipped:?}"
    );
}
