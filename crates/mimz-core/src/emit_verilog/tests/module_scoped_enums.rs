use super::*;

/// Full lex → parse → check → emit pipeline for an import-free source — the
/// module-level `emit_src` skips `checker::check`, but the enum-width facts
/// this test's `State` type needs (`inferred_total_width`) are only filled
/// in by the checker.
fn compile(src: &str) -> String {
    let asts = [parse(src)];
    crate::checker::check(&asts).expect("checks");
    let project = Project::from_files(&asts).unwrap();
    emit(&project, &asts).expect("emit should succeed")
}

/// Fuzzer regression (`lex_parse_compile`, crash-459469cb…): two sibling
/// modules in the SAME file each declaring their own module-local
/// `enum State { .. }` — an ordinary, legal FSM pattern (module-local enums
/// are scoped to their own module, so reusing the name across sibling
/// modules is not a conflict). `Project::resolve_enum`'s flat per-file
/// table used to see 2+ candidates for the bare name `State` and report a
/// false ambiguity, which `build_decls`'s `resolved_kind` then misread as
/// "not an enum, must be a nested bundle" and panicked. Regression for the
/// fix in `Emitter::resolve_enum` (`module/ports.rs`), which checks the
/// CURRENT module's own local enums first.
#[test]
fn sibling_modules_with_same_named_local_enum_do_not_panic() {
    let v = compile(
        "module A {\n  clock clk\n  reset rst\n  in go: bit\n  out done: bit\n  \
         enum State { Idle, Run }\n  reg state: State = State.Idle\n  \
         on rise(clk) {\n    if state == State.Idle {\n      if go { state <- State.Run }\n    } \
         else {\n      state <- State.Idle\n    }\n  }\n  \
         done = match state {\n    State.Idle => 1\n    State.Run => 0\n  }\n}\n\
         module B {\n  clock clk\n  reset rst\n  in go: bit\n  out done: bit\n  \
         enum State { Idle, Run }\n  reg state: State = State.Idle\n  \
         on rise(clk) {\n    if state == State.Idle {\n      if go { state <- State.Run }\n    } \
         else {\n      state <- State.Idle\n    }\n  }\n  \
         done = match state {\n    State.Idle => 1\n    State.Run => 0\n  }\n}\n",
    );
    assert!(v.contains("module A"));
    assert!(v.contains("module B"));
}

/// A file-level enum has no item inside the module that uses it, so its
/// constants have to be declared there all the same.
#[test]
fn a_file_level_enum_is_declared_in_the_module_that_uses_it() {
    let v = compile(
        "enum St { Idle, Run }\nmodule En {\n  clock clk\n  reset rst\n  in go: bit\n  \
         out st: bits[1]\n  reg s: St = St.Idle\n  on rise(clk) {\n    \
         s <- if go { St.Run } else { St.Idle }\n  }\n  st = encoding(s)\n}\n\
         module Other {\n  in a: bit\n  out y: bit\n  y = a\n}\n",
    );
    assert!(v.contains("localparam [0:0] ST_IDLE = 0;"), "{v}");
    assert!(v.contains("localparam [0:0] ST_RUN = 1;"), "{v}");
    assert_eq!(v.matches("ST_IDLE = 0").count(), 1, "only where used:\n{v}");
}

/// A signal that happens to carry an unused enum constant's name is not a use.
#[test]
fn an_unused_file_level_enum_does_not_clash_with_a_signal() {
    let v = compile(
        "enum St { Idle }\nmodule N {\n  in a: bit\n  out o: bit\n  \
         wire ST_IDLE: bit = !a\n  o = ST_IDLE\n}\n",
    );
    assert!(!v.contains("localparam"), "{v}");
}
