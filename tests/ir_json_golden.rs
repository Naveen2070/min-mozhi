//! Golden snapshot tests for the Yosys JSON backend (synthesis v1, phase 2).
//!
//! For the same five `.mimz` sources as `tests/ir_golden.rs`, compile through
//! load -> check -> elaborate (`SimMode::Lower`) -> lower -> optimize ->
//! `backend::json::emit` and lock the text against
//! `tests/golden/ir_json/<name>.json`.
//!
//! The `"creator"` line carries the compiler version, which changes every
//! release, so it is stripped before comparing (and the golden files hold the
//! stripped text).
//!
//! To regenerate after an INTENDED backend change:
//! `MIMZ_UPDATE_GOLDENS=1 cargo test --test ir_json_golden` - then review
//! the diff like any other code change.

use std::path::PathBuf;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn check_golden(example_path: &str, golden_path: &str) {
    let update = std::env::var("MIMZ_UPDATE_GOLDENS").is_ok();

    let full_path = repo().join(example_path);
    let files = match mimz::project::load_project(&full_path) {
        Ok(files) => files,
        // `LoadError` intentionally has no `Debug`; see tests/stdlib.rs.
        Err(_) => panic!("failed to load {}", full_path.display()),
    };
    let asts: Vec<mimz_core::ast::File> = files.iter().map(|f| f.ast.clone()).collect();
    if let Err(errors) = mimz_core::checker::check(&asts) {
        panic!("{} failed checking: {errors:?}", full_path.display());
    }
    let design = mimz_core::elaborate::elaborate_project_with_mode(
        &asts,
        None,
        &Default::default(),
        mimz_core::elaborate::SimMode::Lower,
    )
    .unwrap_or_else(|e| panic!("{} failed to elaborate: {e:?}", full_path.display()));
    let mut module = mimz_core::ir::lower(&design);
    mimz_core::ir::opt::optimize(&mut module);
    let full = mimz_core::backend::json::emit(&module).text;
    assert!(
        full.lines()
            .any(|l| l.trim_start().starts_with("\"creator\": \"mimz ")),
        "no creator line"
    );
    let text: String = full
        .lines()
        .filter(|l| !l.trim_start().starts_with("\"creator\":"))
        .map(|l| format!("{l}\n"))
        .collect();
    let text = text.as_str();

    let golden_full = repo().join(golden_path);
    if update {
        std::fs::create_dir_all(golden_full.parent().unwrap()).unwrap();
        std::fs::write(&golden_full, text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&golden_full)
        .unwrap_or_else(|_| {
            panic!(
                "missing golden {} - run with MIMZ_UPDATE_GOLDENS=1 to create it",
                golden_full.display()
            )
        })
        .replace("\r\n", "\n");
    assert_eq!(
        text, want,
        "JSON for {example_path} drifted from {golden_path} - if this is an intentional \
         backend change, regenerate with `MIMZ_UPDATE_GOLDENS=1 cargo test --test ir_json_golden` \
         and review the diff"
    );
}

#[test]
fn adder_example_matches_golden_json() {
    check_golden(
        "examples/english/adder.mimz",
        "tests/golden/ir_json/adder.json",
    );
}

#[test]
fn mux4_example_matches_golden_json() {
    check_golden(
        "examples/english/mux4.mimz",
        "tests/golden/ir_json/mux4.json",
    );
}

#[test]
fn pll_extern_example_matches_golden_json() {
    check_golden(
        "tests/fixtures/extern/pll.mimz",
        "tests/golden/ir_json/pll.json",
    );
}

#[test]
fn async_reset_example_matches_golden_json() {
    check_golden(
        "examples/english/async_reset.mimz",
        "tests/golden/ir_json/async_reset.json",
    );
}

#[test]
fn regfile_example_matches_golden_json() {
    check_golden(
        "examples/english/regfile.mimz",
        "tests/golden/ir_json/regfile.json",
    );
}
