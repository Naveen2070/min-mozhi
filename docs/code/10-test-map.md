# 10 - Test Map: What Is Covered, What Isn't, and Why

Every test, what it locks in, and what a failure means. Update this page
when tests are added or removed (the count below is asserted nowhere -
this page is the human ledger).

> **Live breakdown:** run **`cargo test-summary --workspace`** instead of
> `cargo test` - it runs the suite, then prints a per-binary table (lib unit,
> each bin, every integration suite, doctests) and a grand total.
> Cross-platform (a standalone dev crate at `tools/test-summary/`, aliased in
> `.cargo/config.toml`); forwards all `cargo test` args (`--release`,
> `--test sim`, …) and honors `REQUIRE_IVERILOG`. Use it to keep the
> hand-maintained counts above honest.
>
> **`--workspace` is required**, not optional: root `Cargo.toml` sets
> `default-members = ["."]` (fast local iteration on the shell crate, kept
> from before the 3-crate workspace split), so a bare `cargo test-summary` /
> `cargo test` only runs the root crate's own tests and silently skips
> `mimz-core` (678 lib unit + 2 crate integration) and `mimz-sim` (172 lib
> unit + 81 crate integration) - **933 tests invisible without the flag**.
> CI (`.github/workflows/ci.yml`) had this exact gap for one day
> (2026-07-10 - 2026-07-11) after the workspace split landed; fixed by
> adding `--workspace` to its clippy/test/doc/build steps.

**1815 tests** as of 2026-12-29 (`cargo test --workspace`; the count is
re-derived from source by `tests/docs_sync.rs`, so this page must track it —
+1 from BUG-138: the Yosys version check in `src/build/toolchain.rs`. Previously at 1791:
+1 from GAP-1 stage 0: the width agreement test in `mimz-core`. Previously at 1790:
+1 from closing GAP-20: `tests/differential_fuzz.rs`. Previously at 1789:
+1 from BUG-120: `emit_verilog/tests/consts_and_translit.rs`. Previously at 1788:
+2 from BUG-118: `checker/tests/names_and_consts.rs`. Previously at 1786:
+3 from BUG-75 and BUG-117: `crates/mimz-core/src/pretty/tests.rs`. Previously at 1783:
+5 from BUG-116 (reserved words): `crates/mimz-core/src/emit_verilog/tests/`. Previously, as of 2026-12-24 at 1778:
+2 from E0005 (BUG-106): `checker/tests/names_and_consts.rs`. Previously, as of 2026-12-23 at 1776: +13 from the fixes before 0.3.0: `tests/ir_vs_sim.rs` (2: the IR against the simulator on the regression designs and on every example); `tests/ir_power_on.rs` (1); one each in `checker/tests/insts.rs`, `parser/tests/wire_inference.rs` and `emit_verilog/tests/module_scoped_enums.rs`, plus one more each in `checker/tests/insts.rs` and `module_scoped_enums.rs` from the second review; and `tests/verilog_vs_sim.rs` (2: the compiled Verilog against the simulator on the regression designs and on every English example); one each in `crates/mimz-core/src/comb.rs` and `crates/mimz-sim/src/sim/kernel.rs` for a signal that shadows a `const`; one in `emit_verilog/module/tests.rs` for a sign cast on a port connection. Previously, as of 2026-12-18 at 1763: +15 from `pipeline(stages = N)`: `parser/tests/pipeline.rs` (8: the expansion, reset 0, the type, argument order, three flavors, E1118, recovery, inside `repeat`); `emit_verilog/tests/pipeline.rs` (2: same Verilog as hand-written registers, one register per stage); `checker/tests/clocks.rs` (4: clean pass, the output's clock domain, a non-clock name, a wire type that does not fit); `lexer/tests.rs` (1: `pipeline` is an active keyword in three flavors). The new `examples/*/pipeline.mimz` joins the four-flavor, golden, Icarus and IR corpus tests without adding a test. Previously, as of 2026-12-13 at 1737: +16 from wire type inference: `parser/tests/wire_inference.rs` (12: the inferred type of each expression shape, E1117 for what cannot be inferred, recovery after a failure, printing as written); `emit_verilog/tests/wire_inference.rs` (2: same Verilog as the written type, follows a parameter override); `checker/tests/widths.rs` (2: the inferred type is checked like a written one). Previously, as of 2026-12-12 at 1721: +1 from making JSON the default netlist: `tests/ir_json_crosscheck.rs`'s `json_and_verilog_flows_agree_on_every_corpus_module` (every corpus module without a black box through both flows in Icarus; runs only with `MIMZ_CROSSCHECK=1`, about five minutes); `tests/synth_flow.rs`'s default-build test now covers JSON and the Verilog build test passes `--netlist verilog`. Previously, as of 2026-12-12 at 1720: +32 from the Yosys JSON backend: `backend/json_tests.rs` (18: one design per mapping rule, including the `$mux` operand swap, signed/unsigned extension, constant and aliased ports, `$dff`/`$adff`, `$mem_v2` with and without guards, a ROM, externs); `tests/ir_json_corpus.rs` (2: well-formed JSON for every corpus module, and Yosys `read_json` + `check -assert`); `tests/ir_json_golden.rs` (5); `tests/synth_flow.rs`'s `mimz_build_with_the_json_netlist_produces_a_bitstream` (the Icarus equivalence and block-RAM tests now run both flows, no new test); `tests/cli.rs`'s `build_rejects_an_unknown_netlist_in_the_config` and `build_rejects_an_unknown_netlist_flag`; `src/build/flow.rs`'s `the_json_script_reads_the_externs_first_then_the_json_netlist` and `a_netlist_name_parses_to_its_format_and_file`; `src/config.rs`'s `config_parses_the_netlist_choice`; `ir/tests/lower_blackbox.rs`'s `net_numbering_does_not_depend_on_hash_order`. Previously, as of 2026-12-12 at 1688: +1 from the block-RAM pin: `tests/synth_flow.rs`'s `a_registered_read_maps_to_block_ram_and_a_combinational_read_does_not` (skips without the OSS CAD Suite); `RamReg` also joins the Icarus equivalence set, no new test. Previously, as of 2026-10-06 at 1687: +6 from the final-review minors (Task 10): `tests/cli.rs`'s `build_reports_two_pins_for_one_port`; `src/build/pins.rs`'s `two_different_pins_for_one_port_are_a_conflict` and `the_same_pin_written_twice_is_not_a_conflict`; `src/commands/build.rs`'s `the_missing_tool_help_matches_where_the_tools_were_looked_for`; `crates/mimz-core/src/backend/tests.rs`'s `project_names_spell_top_level_ports_like_the_ast_emitter` and `a_memory_too_deep_for_logic_is_a_limitation`. Previously, as of 2026-10-06 at 1681: +3 from the final branch review (I1/I2): `tests/cli.rs`'s
`build_explains_a_pcf_line_that_names_a_whole_vector_port`;
`src/commands/build.rs`'s `a_pcf_name_that_is_a_port_but_not_a_pin_gets_a_bit_hint`
and `the_target_line_names_the_chip_even_without_a_board`. Previously, as of
2026-10-05 at 1678: +11 from Task 9 batch B (synthesis v1 phase 1): `tests/cli.rs`'s
`build_flag_board_beats_config_board`, `build_config_board_is_used_without_the_flag`,
`build_flag_pcf_beats_config_pcf`, `build_rejects_a_zero_config_freq`,
`build_shows_the_source_name_of_an_unpinned_tamil_port` and
`doctor_finds_the_config_toolchain`; `src/commands/build.rs`'s
`the_flag_beats_the_config_which_beats_the_board_which_beats_12` and
`a_renamed_port_shows_both_spellings`; `src/build/flow.rs`'s
`clocks_that_differ_only_after_a_dollar_are_kept_apart` and
`a_quote_in_an_extern_path_is_rejected_before_anything_runs`;
`tests/synth_flow.rs`'s
`an_async_reset_clears_the_synthesized_register_between_edges` (skips without
the suite). `tests/ir_verilog_diff.rs` now checks the 4 `DualEdge` designs
shifted by one tick (no new test; 228 checked, 2 extern skips). Previously, as
of 2026-10-05 at 1667: +3 from batch A fix round 1, all in `backend/tests.rs`:
`tamil_extern_parameters_that_romanize_alike_stay_distinct`,
`project_names_make_the_backend_spell_externs_like_the_ast_emitter` and
`project_names_cover_a_clock_declared_before_a_colliding_port`
(`emit_with_names` + `emit_verilog::project_names`). Previously, as of
2026-10-05 at 1664: +14 from the batch A review fixes (synthesis v1 phase 1 Task 9): checker
`arrays.rs`'s `an_extern_alias_that_is_not_a_verilog_identifier_is_e1303` and
`a_legal_verilog_identifier_alias_checks_clean` (E1303);
`ir/tests/lower_blackbox.rs`'s `an_alias_equal_to_the_module_name_is_still_aliased`,
`an_extern_without_an_alias_is_not_aliased` and
`an_extern_clock_connected_to_a_non_identifier_is_s0133`;
`ir/tests/parse_line.rs`'s `a_blackbox_alias_equal_to_its_name_round_trips_as_aliased`,
`an_unaliased_blackbox_prints_no_equals`, `malformed_blackbox_heads_have_clear_errors`,
`a_rising_edge_memory_may_spell_its_edge` and `an_unknown_memory_edge_is_an_error`;
`backend/tests.rs`'s `tamil_extern_ports_that_romanize_alike_stay_distinct_like_the_ast_emitter`,
`an_aliased_name_is_kept_verbatim_and_an_unaliased_one_is_romanized`,
`a_zero_width_port_is_a_limitation` and `sign_extending_an_empty_operand_is_a_limitation`.
Previously, as of 2026-10-04 at 1650: +5 from the real-toolchain flow tests (synthesis v1 phase 1 Task 7): the new
`tests/synth_flow.rs` (4, all skip without the OSS CAD Suite:
`synthesized_netlists_match_ir_exec` runs Yosys's `synth_ice40` netlist of 7
designs in Icarus with `cells_sim.v` against `ir::exec`,
`mimz_build_produces_a_bitstream`, `building_twice_overwrites_the_work_folder`,
`a_tool_failure_points_at_its_log`) and `tests/cli.rs`'s
`build_accepts_a_work_folder_and_does_not_create_the_default` (`--work`).
Previously, as of 2026-10-04 at 1645: +3 from `mimz build` fix round 1: `only_the_last_max_frequency_line_per_clock_survives_with_its_suffix_stripped`
(`src/build/flow.rs`), `build_resolves_config_verilog_files_against_mimz_toml`
and `build_rejects_a_zero_freq` (`tests/cli.rs`). Previously, as of 2026-10-04
at 1642: +9 from `mimz build` (synthesis v1 phase 1 Task 6): 3 pure flow unit tests
in `src/build/flow.rs` ([`lib-unit/build.md`](test-map/lib-unit/build.md)),
`config_parses_the_build_table`, and 5 no-toolchain error tests in
`tests/cli.rs` (`E1501`-`E1505`). Previously, as of 2026-10-04 at 1633: +15 from `mimz build`'s boards, pins and toolchain (synthesis v1 phase 1
Task 5): unit tests in `src/build/{boards,pins,toolchain}.rs`, listed in
[`lib-unit/build.md`](test-map/lib-unit/build.md). Previously, as of
2026-10-04 at 1618: +1 from the whole-corpus IR-Verilog check (synthesis v1 phase 1 Task 4):
`tests/ir_verilog_diff.rs` simulates every corpus module's emitted Verilog in
Icarus and compares 8 ticks of outputs with `ir::exec` (224 modules; 4
mixed-edge `dual_edge` designs and 2 extern fixtures pinned as skips; helpers
in `tests/support/ir_sim.rs`). Previously, as of 2026-10-03 at 1617: +23 from the Verilog backend (synthesis v1 phase 1 Task 3, incl. fix round 1):
17 unit tests in
`backend/tests.rs` (signed and unsigned arithmetic widening, left shift,
signed compare, mux polarity, sized constants, logic ops, async reset on a
falling edge, memory read guards for power-of-two and other depths, ROM,
parameterized and aliased externs, Tamil names, an extern with Tamil names
matching the AST emitter, the bitwise output-width limitation, `legal_name`),
`ir/tests/failure.rs`'s `a_limitation_while_emitting_is_a_limitation`, and the
five `tests/ir_verilog_golden.rs` goldens. Previously, as of 2026-10-03 at 1594:
+6 from completing the IR data a backend needs (synthesis v1 phase 1 Task 2):
`lower_blackbox.rs`'s `an_extern_clock_input_is_a_blackbox_pin`,
`an_extern_instance_carries_its_parameters` and
`an_extern_alias_carries_its_verilog_name`; `lower_mem.rs`'s
`a_falling_edge_memory_write_keeps_its_edge`; `parse_line.rs`'s
`a_blackbox_with_a_verilog_name_and_params_round_trips` and
`a_falling_edge_memory_round_trips`. Previously, as of 2026-10-02 at 1583:
+4 from signed pins in the IR line format (synthesis pre-prep Task 4):
`ir/tests/parse_line.rs`'s `a_signed_name_form_pin_round_trips`,
`a_signed_bracket_form_pin_round_trips`, `an_unknown_pin_suffix_is_an_error`
and `signed_arithmetic_parsed_from_text_executes_signed`. Previously, as of
2026-10-02 at 1579: +1 from `Display` for `ValidationError` (synthesis pre-prep Task 3):
`ir/tests/validate.rs`'s `every_validation_error_has_a_one_line_message`.
Previously, as of 2026-10-02 at 1578: +2 from typed IR limitations (synthesis pre-prep Task 2): `ir/tests/failure.rs`
replaced `unimplemented_is_a_limitation` and
`the_loop_budget_panic_is_a_limitation` with
`a_declared_limitation_is_a_limitation`, `a_bare_unimplemented_is_internal`,
`the_text_alone_no_longer_makes_a_limitation` and
`a_limitation_does_not_leak_into_the_next_catch`. Previously, as of
2026-10-02 at 1576: +6 from the per-register reset / `Adff` change (synthesis pre-prep Task 1):
`lower_regs.rs`'s `an_async_reset_register_lowers_to_adff`,
`a_sync_reset_register_still_lowers_to_mux_and_dff`,
`an_async_reset_on_a_falling_edge_keeps_the_edge`,
`a_child_keeps_its_own_async_reset_under_a_sync_parent` and
`a_child_reset_follows_its_connection`, plus `parse_line.rs`'s
`an_adff_round_trips_through_line_text`. Previously, as of 2026-10-02 at
1570: +2 from the constant-`if` dead-branch fix (gaps.md GAP-1): `lower_if.rs`'s
`a_constant_taken_branch_never_lowers_a_dead_branch_that_names_nothing` and
`a_constant_taken_branch_still_takes_a_real_dead_branchs_width`; the `mimz ir`
internal-error reproducer (`tests/fixtures/ir_cli/internal.mimz`, `INTERNAL`
in `ir/tests/failure.rs`) now reproduces BUG-78 instead. Previously, as of
2026-10-01 at 1568: +2 from `mimz ir --stats` (phase 2 of
`docs/superpowers/plans/2026-10-01-ir-pipeline-cli.local.md`): `tests/cli.rs`'s
`ir_stats_prints_both_columns_to_stderr` and
`ir_stats_without_the_optimizer_has_one_column`. Previously, as of 2026-10-01
at 1566: +2 from the `mimz ir` final-review fixes: `tests/cli.rs`'s
`ir_extern_design_prints_no_simulation_warning` and the new
`crates/mimz-core/tests/failure_hook.rs` (1:
`a_panic_outside_catch_reaches_the_previous_hook`, its own process so its
custom hook is the one `ir::failure` chains to). Previously, as of
2026-10-01 at 1564: +25 from the IR optimizer pipeline and `mimz ir` command
(`docs/superpowers/plans/2026-10-01-ir-pipeline-cli.local.md`): the new
`crates/mimz-core/src/ir/tests/opt_pipeline.rs` (1:
`optimize_runs_all_three_passes_to_a_fixpoint`), the new
`crates/mimz-core/src/ir/tests/failure.rs` (13: `ir::failure::catch`'s
classification, panic site, innermost/default/nested span stack, other-thread
isolation, backtrace, `resume`, and two real-source reproducers, one per
failure class) and `tests/cli.rs` (+11 `ir_*`: line/s-expression output,
`--no-opt`, `--module`, `-o`, an unwritable `-o`, both failure reports,
`-d` backtrace, `--panic` crash vs a clean limitation). Previously, as of
2026-09-29 at 1539: +4 from the final-review fixes on the IR lowering and validate plan:
`lower_if.rs` (+2: `a_callers_let_constant_never_decides_a_callees_condition`,
`a_callers_let_constant_never_folds_a_callees_let`) and `validate.rs` (+2:
`a_declared_extern_output_named_q_is_driven_once`,
`a_declared_extern_input_named_out_is_not_a_driver`). Previously, as of
2026-09-29 at 1535: +8 from the IR lowering and validate fixes
(`docs/superpowers/plans/2026-09-29-ir-lowering-validate-fixes.local.md`):
the new `crates/mimz-core/src/ir/tests/lower_if.rs` (4:
`an_all_constant_if_is_sized_to_its_declared_port`,
`an_all_constant_if_with_different_branches_keeps_both_values`,
`a_constant_condition_never_lowers_its_dead_branch`,
`a_constant_condition_over_two_signals_reads_the_taken_one`),
`lower_blackbox.rs` (+2: `a_lowered_extern_instance_validates_clean`,
`a_lowered_extern_instance_survives_the_optimizer`) and `validate.rs` (+2:
`an_extern_output_also_driven_by_a_cell_is_a_multiple_driver`,
`an_extern_output_with_no_declared_shape_stays_undriven`).
Previously, as of 2026-09-29 at 1527: +17 from the new `crates/mimz-core/src/ir/tests/opt_mux_simplify.rs` and +1
from the new `tests/ir_opt_corpus.rs`
(`docs/superpowers/plans/2026-09-27-ir-mux-simplify.local.md`), covering
`ir::opt::simplify_muxes`, `ir::opt::for_each_read_net_mut`, the
`BlackBox`-skipping `ir::opt::driving_cell`, and all three optimizer passes
over the example corpus:
`for_each_read_net_mut_rewrites_readers_and_skips_drivers`,
`driving_cell_skips_a_blackbox_pin_named_out`,
`a_constant_one_select_bypasses_to_a`,
`a_constant_zero_select_bypasses_to_b`,
`a_chain_of_bypassed_muxes_resolves_to_the_source`,
`a_parameter_select_folds_then_bypasses`,
`identical_data_nets_bypass_the_mux`,
`equal_constant_data_bits_bypass_the_mux`,
`only_the_identical_bits_of_a_hold_mux_are_bypassed`,
`a_named_wire_over_a_bypassed_mux_stays_readable`,
`leaves_a_mux_with_a_live_select_and_different_data_alone`,
`a_second_call_reports_no_change`,
`r3_skips_an_inner_mux_on_the_a_side`,
`r3_skips_an_inner_mux_on_the_b_side`,
`r3_keeps_an_inner_mux_that_has_another_reader`,
`r3_leaves_nested_muxes_on_different_selects_alone`,
`never_bypasses_a_mux_that_feeds_a_shift_amount` (final-review fix) and
`optimizer_passes_preserve_every_example`.
Previously, as of 2026-09-27 at 1509: +13 from the new `crates/mimz-core/src/ir/tests/opt_dead_cell_elim.rs`
(`docs/superpowers/plans/2026-09-27-ir-dead-cell-elim.local.md`), covering
`ir::opt::eliminate_dead_cells` and `ir::opt::driving_cell`:
`driving_cell_maps_out_nets_only`, `removes_the_cell_of_an_unread_wire`,
`removes_a_whole_unread_chain_in_one_call`,
`keeps_a_wire_that_feeds_an_output_port`,
`keeps_every_input_of_a_register_nobody_reads`,
`a_removal_leaves_no_undriven_net`,
`drops_the_signals_entry_of_an_unread_named_wire`,
`keeps_every_out_net_of_a_partly_read_cell`,
`removes_the_inputs_fold_constants_orphans`,
`keeps_a_cell_that_only_feeds_a_mem_read_address`,
`keeps_the_driver_of_a_register_clock`,
`keeps_the_driver_of_a_blackbox_pin` and `a_second_call_reports_no_change`.
Previously, as of 2026-09-27 at 1496: +1 from `crates/mimz-core/src/ir/tests/lower_fn_inline.rs`'s
`if_else_both_returning_signed_operands_of_different_widths_sign_extends`, a
final-review fix (2026-09-27) for the 2026-09-23 mux-width-gaps plan:
`widen_to`'s sign-extend branch had no test reaching it through
`push_mux_cell` before this — every checker-valid `match`/`if` now routes
through `target_width` threading first, so the gap was only reachable via a
hand-built, checker-bypassing shape (the same one
`if_else_both_returning_produces_one_mux_selected_on_cond` already used,
made signed). Previously, as of 2026-09-24: +11 from the new
`crates/mimz-core/src/ir/tests/opt_const_fold.rs`
(`docs/superpowers/plans/2026-09-24-ir-const-fold.local.md`) —
`net_consts_maps_every_const_driven_net_to_its_bit`,
`folds_an_add_whose_inputs_are_both_constant`,
`leaves_a_cell_with_one_non_constant_input_alone`,
`folds_a_multi_hop_chain_regardless_of_cell_order`,
`a_second_call_on_a_folded_module_reports_no_change`,
`folds_a_signed_add_with_its_operands_signedness`,
`folds_concat_and_slice_in_execs_bit_order`,
`never_folds_a_dff_even_with_a_constant_d`,
`never_folds_a_mem_even_with_constant_write_pins`,
`skips_a_candidate_too_wide_for_the_executor` and
`does_not_fold_a_shift_amount_that_lower_sized_as_runtime`, pinning the first
pass of the IR optimizer track: `ir::opt::fold_constants` replaces a
pure-combinational cell whose every input is compile-time constant with a
`Const` cell carrying the same value, reusing `ir::exec::Executor` on a
throwaway module rather than a second per-`CellKind` evaluator, iterated to a
fixpoint via `ir::opt::run_to_fixpoint`. Two guards not named by the design
spec were added and are logged as Decisions in `docs/log/2026-09-24.md`:
skip any candidate wider than 128 bits (`exec`'s net reconstruction panics
past that), and never fold a `Shl`'s exact shift-amount driver (folding it
flips `validate`'s width expectation from worst-case to exact). Previously,
as of 2026-09-23: +3 from `crates/mimz-core/src/ir/tests/lower_mux.rs` and +1
from the new
`crates/mimz-core/src/ir/tests/lower_sync_loop_width.rs`
(`docs/superpowers/plans/2026-09-23-ir-mux-width-gaps.local.md`) —
`mux_chain_widens_a_narrower_arm_to_match_a_wider_sibling`,
`mux_chain_sign_extends_a_narrower_signed_arm`,
`match_with_all_constant_arms_narrower_than_out_widens_to_the_declared_port_width`,
and `sync_loop_counter_increment_does_not_grow_past_its_declared_width`,
closing GAP-1's newest sub-gap (24 examples failing `ir::validate` with `Mux`
`WidthMismatch`): `push_mux_cell` now zero/sign-extends a narrower Mux
operand to match its sibling instead of wiring mismatched widths straight
into the cell, `lower_match`'s no-sibling fallback now sizes to its
caller's declared width instead of only its own widest arm, and
`sync_loop_lower.rs`'s counter increment uses `+%` instead of `+` so it
never grows past the counter's own declared width. A fifth pre-existing
test needed no code change at all — `lowers_match_with_int_arms_and_wildcard_to_chained_mux_eq`
passes now by construction, not by assertion update — and one more
pre-existing test's assertion was corrected
(`if_else_both_returning_produces_one_mux_selected_on_cond`,
`lower_fn_inline.rs`: it was unknowingly asserting the pre-fix
exact-net-identity behavior that the fix's widening now legitimately
changes); +5 from `crates/mimz-core/src/ir/tests/lower_loops.rs` (2026-09-10
IR-base-gap-closure plan, Task 7) —
`fn_loop_range_form_first_match_wins`,
`fn_foreach_elements_form_accumulates_array`,
`seq_loop_unrolls_into_four_const_bindings`,
`seq_loop_var_resizes_against_a_wider_sibling` and
`seq_foreach_syntax_lowers_via_preexisting_unroll_pass`, pinning `ir::lower`'s
last remaining gap before the optimizer track: `FnStmt::Loop`/`FnStmt::ForEach`
now unroll via compile-time statement splicing (reusing the existing
`Let`/`If`/`Return` arms, so `return`'s first-match-wins priority falls out
for free — see `fn_array_search.mimz`), and `SeqStmt::Loop` unrolls by
threading the loop variable through the same `locals` binding channel
`fn`-body calls already used (not a new side-channel, which would have
silently reintroduced `expr_memo`'s per-iteration cache-corruption hazard).
`SeqStmt::ForEach` turned out to already be dead code by the time this task
started (`elaborate::module::lower_foreach_in_seq` eliminates it before
`ir::lower` ever runs) — the last test proves that pre-pass invariant holds
rather than merely asserting it; +5 from
`crates/mimz-core/src/ir/tests/lower_builtins.rs` (2026-09-10
IR-base-gap-closure plan, Task 6 fix round 2) —
`a_runtime_bit_select_is_unsigned_even_over_a_signed_base`,
`a_slice_and_a_constant_bit_select_are_unsigned_even_over_a_signed_base`,
`min_over_two_slices_of_signed_bases_compares_unsigned`,
`an_if_expressions_result_inherits_its_branches_signedness` and
`a_match_expressions_result_inherits_its_arms_signedness`, pinning the
operand SHAPES round 1 never reached: a slice or bit-select is
unconditionally unsigned (`width_rules::slice_result`), while an `if`/`match`
result carries its branches' shared signedness; +4 from the same file (2026-09-10
IR-base-gap-closure plan, Task 6 fix round) —
`extend_of_a_computed_signed_expression_sign_extends`,
`min_over_a_computed_signed_operand_compares_signed`,
`min_max_with_a_literal_operand_size_and_sign_the_literal_to_its_sibling`
and `abs_and_neg_over_a_computed_signed_operand_grow_by_one_bit`, pinning
Task 6's features over COMPUTED (not bare-port) operands: `lower_binop` now
computes its result's `Bits::signed` from its operands the same way the
checker's `width_rules` does, and `min`/`max` give a literal operand the
same resize-and-inherit treatment `ExprKind::Binary`'s comparison path
already had; +2 from `crates/mimz-core/src/ir/tests/lower_binops.rs` (2026-09-10
IR-base-gap-closure plan, Task 6) —
`neg_on_a_signed_operand_grows_by_one_bit_matching_the_checker` and
`mul_by_a_literal_sizes_the_literal_to_the_other_operands_width_not_its_own`,
pinning the task's two named width divergences: `UnOp::Neg`'s `out` pin now
grows by one bit when its operand is signed (matching `checker::widths::
ops`'s `Signed(n) -> Signed(n+1)`), and a `Mul` literal operand now sizes to
the OTHER operand's declared width before the multiply instead of its own
natural width. The same round also gives `ir::Bits` a per-value `signed`
field and lowers `min`/`max`/`abs` and `extend`'s sign-dependent branch for
real (previously refused loudly) — those land as REWRITES of pre-existing
tests in `lower_builtins.rs`/`lower_binops.rs` (net test count unchanged: a
`should_panic` regression test becomes a real value-level assertion, e.g.
`min_is_refused_loudly` -> `min_lowers_and_picks_the_smaller_signed_operand`)
rather than new test functions, so they don't add to this count; see GAP-1's
"ir::Bits has no signed bit in v1" in `docs/audit/gaps.md`; +3 from
`crates/mimz-core/src/ir/tests/lower_bitselect_write.rs` (2026-09-10
IR-base-gap-closure plan, Task 4) —
`lowers_constant_bit_select_write_as_a_masked_merge`,
`lowers_runtime_bit_select_write_via_eq_mux_chain`, and
`lowers_constant_slice_write_as_a_masked_merge`, pinning that a bit-select or
slice LValue write (`q[3] <- ...`, `q[7:4] <- ...`) lowers as a per-bit merge
into the target's current value instead of panicking — a constant index/
bounds is pure re-pointing (no new cell), a runtime index builds one Eq +
one merge Mux per bit position; +1 from
`crates/mimz-core/src/ir/tests/lower_fn_inline.rs` (2026-09-10
IR-base-gap-closure plan, Task 3) —
`fn_if_return_mux_sizes_literals_to_the_declared_return_width`, pinning that
`lower_fn_stmts`'s if/return mux tree sizes each literal branch to the
function's declared return width instead of the widest literal's own
natural width — the third call site of the literal/const context-sizing bug,
fixed via the existing `lower_expr_sized` helper; a further +2 from
`crates/mimz-core/src/ir/tests/lower_consts.rs` (GAP-1 residual
Task 2, 2026-09-08) —
`fn_body_references_file_level_const_as_shift_amount` and
`module_body_references_module_parameter_directly`, pinning that
`ir::lower` resolves a module parameter/file-level `const` referenced as a
plain identifier instead of panicking; see GAP-1's "panicked on any module
parameter or file-level `const`" sub-gap in `docs/audit/gaps.md`; +4 from
`crates/mimz-core/src/ir/tests/lower_binops.rs` (GAP-1 residual Task 3,
2026-09-08) —
`debug_wrapper_shaped_bare_literal_in_a_wire_driver_sizes_to_the_declared_output_width`,
`traffic_light_shaped_enum_match_arms_size_their_tags_to_the_scrutinees_width`,
`sync_loop_search_shaped_compile_time_subtraction_sizes_down_to_the_narrower_counter_width`,
and (added in a same-day review fix)
`a_wide_compile_time_constant_expression_lowers_exactly_not_saturated_to_i128_max`,
pinning that a bare literal, a const/param identifier, or a larger
compile-time-constant expression built from those now sizes to its
use-context width instead of its own natural/arithmetic-growth width. The
third test pins the direction-reversal case — a constant EXPRESSION can
come out WIDER than its sibling, not just narrower, so the fix picks which
side to re-lower by asking "is this side const-foldable", not "is this side
narrower". The fourth pins a review finding: the constant-expression
fallback must fold through `crate::value::const_eval_wide`, not the
`i128`-saturating `const_eval`, or a checker-legal wide constant (`bits[200]
w = 1 << 190;`) silently lowers to a wrong (`i128::MAX`-saturated) value with
no error anywhere. See GAP-1's "sized at its own natural width" sub-gap in
`docs/audit/gaps.md` (this also accounts for a pre-existing +4 gap between
the prior "1418" figure and HEAD's actual count that predates this round
and wasn't re-derived here — a pre-2026-09-08 doc-sync miss, not
attributable to either of the two rounds just described); a further +2 from
`crates/mimz-core/src/ir/tests/lower_binops.rs` and
`crates/mimz-core/src/ir/tests/validate.rs`, pinning `Shl`'s `out` pin at
`width_rules::shift_result`'s worst-case growth instead of the left operand's
own width (a growing left shift used to truncate silently) and the matching
`validate` cross-check; see GAP-1's `Shl`/`Shr` sub-gap in
`docs/audit/gaps.md`; a further +2 from `crates/mimz-core/src/ir/tests/validate.rs`'s
`rejects_an_output_port_never_driven_by_any_cell` and
`tests/ir_validation.rs`'s `undriven_output_port_fixture_is_rejected`, closing
`validate.rs`'s direction-blind driven-set seeding — an `out` port's nets are
no longer marked "driven" just by being a port; a further +4 from
`crates/mimz-core/src/ir/tests/lower_builtins.rs` — the re-added
`extend(signed(a), 16)` refusal fixture plus three `ir::exec`-executed
`nand`/`nor`/`xnor` value checks; a further +2 from
`crates/mimz-core/src/ir/tests/lower_binops.rs` (2026-09-05, GAP-1 residual
Task 1) —
`shl_with_a_compile_time_constant_amount_sizes_exactly_not_worst_case` and
`shl_result_feeding_a_matched_width_cell_validates_cleanly_when_amount_is_constant`,
pinning `lower_binop`'s new exact sizing for a compile-time-constant shift
amount (and `ir::validate`'s matching `shl_const_amount` cross-check) — see
GAP-1's "narrower than originally scoped" sub-gap in `docs/audit/gaps.md`; a
final +3 from `crates/mimz-core/src/ir/tests/validate.rs` (2026-09-05,
GAP-1 residual Task 2) — `accepts_a_legitimately_sized_output_port`,
`rejects_an_extend_no_op_output_wider_than_its_declaration`, and
`hand_parsed_fixture_with_no_declared_width_skips_the_port_width_check`,
pinning `validate`'s new sixth check (`Module::port_declared_widths` vs.
each output port's lowered `Bits::width()`) that catches an over-wide
output port silently reaching a `bits[N]` port declaration — see GAP-1's
"silent, not a loud `WidthMismatch`" sub-gap in `docs/audit/gaps.md`; a
further +1 from `tests/ir_validation.rs`'s
`shift_growth_too_wide_fixture_is_rejected` (2026-09-05, GAP-1 residual
Task 3) — pinning that `validate()` now REPORTS a pathologically-wide
`Shl` growth as `ValidationError::ShiftGrowthTooWide` instead of
panicking; see GAP-1's "checker-legal program can panic" sub-gap in
`docs/audit/gaps.md`; a final +1 from
`crates/mimz-core/src/ir/tests/lower_binops.rs`'s
`shift_chains_lowered_per_node_match_the_ast_kernels_fused_evaluation`
(2026-09-05, GAP-1 residual Task 4) — confirms `ir::lower` + `ir::exec`
already agree numerically with the AST kernel's fused
`value::binary::eval_shift_chain` on BUG-34's repro shape, its mirror, and
a 3-step chain, exhaustively over an 8-bit domain, as a side effect of
Task 1's exact constant-amount `Shl` sizing — no lowering-side fusion
needed; see GAP-1's "fused shift chains" sub-gap (now RESOLVED) in
`docs/audit/gaps.md`; a final +4 (2026-09-05, GAP-1 residual Task 5) — +2 in
`crates/mimz-core/src/ir/tests/lower_binops.rs`
(`signed_ordering_comparisons_execute_with_the_right_sign`,
`a_natural_width_literal_operand_keeps_the_comparison_unsigned` — renamed
`a_literal_operand_is_sized_to_its_signed_siblings_width_and_the_comparison_is_signed`
by GAP-1 residual Task 3, 2026-09-08, which closed the boundary this test
used to pin) and +2 in
`crates/mimz-core/src/ir/tests/parse_line.rs`
(`round_trips_signed_and_unsigned_ordering_comparisons`,
`an_unknown_comparison_bracket_argument_is_rejected`), pinning the new
`signed` flag on `CellKind::{Lt,Le,Gt,Ge}` — its sign-aware execution, the
literal-width boundary it deliberately does NOT cross (later closed, see
above), and its text-format round trip; see GAP-1's signed-comparison
sub-gap in `docs/audit/gaps.md`; a
final +2 in `crates/mimz-core/src/ir/tests/lower_binops.rs` from Task 5's
review fix round (`a_negated_operand_keeps_the_comparison_unsigned`,
`a_signed_cast_over_an_identifier_makes_the_comparison_signed`), pinning the
two shapes that decide whether `expr_is_definitely_signed`'s answer is
trustworthy — a negated operand, whose lowered width is one bit short of the
checker's type width, and the `signed(<Ident>)` headline case, in both its
accepting and refusing forms; a final net +1 (2026-09-07, GAP-1 residual
Task 6) in `crates/mimz-core/src/ir/tests/lower_mem.rs` — replaced
`a_second_read_at_a_different_address_panics` with two tests,
`a_second_read_at_a_different_address_grows_a_second_port` and
`a_second_read_at_the_same_address_reuses_the_port`, pinning that
`ir::lower` now grows an independent `(raddr, rdata)` port per distinct
lowered read address instead of panicking on a second one — see GAP-1's
single-memory-read-port sub-gap (now RESOLVED) in `docs/audit/gaps.md`); a
further +2 from `crates/mimz-core/src/ir/tests/lower_unary_concat_slice.rs`
(GAP-1 residual Task 4, 2026-09-08) —
`lowers_replicate_reuses_same_nets` and
`lowers_replicate_preserves_msb_first_ordering`, pinning
`ExprKind::Replicate`'s new lowering (pure bit-vector reassembly, same
net-reuse/MSB-first-source-order strategy as `Concat`); see GAP-1's
`ExprKind::Replicate` sub-gap (now RESOLVED) in `docs/audit/gaps.md`; a
further +2 from the same file (GAP-1 residual Task 5, 2026-09-08) —
`lowers_constant_index_to_a_single_bit_repoint` and
`lowers_runtime_index_via_shr_and_a_zero_slice`, pinning `ExprKind::Index`'s
new plain-vector bit-select lowering (constant index: pure re-pointing;
runtime index: composes the existing `Shr` lowering with a fixed net-0
slice); see GAP-1's plain-vector-index sub-gap (now RESOLVED) in
`docs/audit/gaps.md`; a final +2 from the new
`crates/mimz-core/src/ir/tests/lower_array_fn_params.rs` (GAP-1 residual
Task 6, 2026-09-08) —
`lowers_constant_index_into_array_param_to_the_flattened_elements_bits` and
`lowers_runtime_index_into_array_param_via_eq_mux_chain`, pinning
array-typed `fn` params' N-scalar flattening (`call_locals`/`call_arrays`
keyed `"{param}_{i}"`, ported unchanged from `emit_verilog`/the AST value
evaluator) AND the matching `ExprKind::Index` array-element branch (constant
index: direct re-pointing to the flattened element; runtime index: an
`Eq`/`Mux` chain over the flattened elements, clamping out-of-range to the
last one) that makes those locals reachable from the fn body — see GAP-1's
array-typed-fn-param sub-gap (now RESOLVED) in `docs/audit/gaps.md`); a
final +1 from `crates/mimz-core/src/ir/tests/lower_binops.rs` (Task 8,
2026-09-08) —
`lower_coalesce_is_unreachable_for_both_source_forms`, running the real
lex -> parse -> check -> elaborate_project -> lower pipeline over both of
`??`'s source forms and confirming empirically that no `BinOp::Coalesce`
node survives elaboration into a `Design` — pins `lower_binop`'s new
`BinOp::Coalesce => unreachable!(...)` arm; see GAP-1's `BinOp::Coalesce`
sub-gap (now RESOLVED) in `docs/audit/gaps.md`); one more from
`crates/mimz-core/src/ir/tests/lower_binops.rs` (2026-09-15) —
`bare_bundle_typed_fn_param_coalesce_unwrap_is_eliminated`, pinning that
`flatten_bundle_refs_expr`'s new `Binary{Coalesce}` case
(`elaborate/bundle.rs`) now also eliminates the unwrap form of `??` used
against a bare bundle-typed `fn` parameter inside that fn's own body
(`h ?? 0`), closing the "bare bundle-typed fn parameter" sub-gap in
`docs/audit/gaps.md`:

| Where it lives                                      |    Count | Kind                                                                                                       |
| --------------------------------------------------- | -------: | ---------------------------------------------------------------------------------------------------------- |
| `crates/mimz-core/src/**` (lib unit)                |     1113 | in-process, `#[cfg(test)] mod tests`                                                                       |
| `crates/mimz-sim/src/**` (lib unit)                 |       91 | in-process                                                                                                 |
| `src/**` (mimz shell crate, lib unit)               |       84 | in-process (`build`, `config`, `emulate`, `project`)                                                       |
| `src/lsp.rs` + `src/main.rs` (bin/lib `mod lsp`)    |        7 | in-process (`lsp`)                                                                                         |
| `src/bin/mimz-bench/` (bin unit)                    |        6 | in-process                                                                                                 |
| `crates/mimz-wasm` (lib unit)                       |        0 | no unit tests - covered via `wasm_parity`                                                                  |
| doctests (×4 crates)                                |        0 | none currently - runnable examples live in `examples/`                                                     |
| `crates/mimz-sim/tests/sim_errors.rs`               |       81 | crate integration                                                                                          |
| `crates/mimz-core/tests/width_rules_conformance.rs` |        2 | crate integration                                                                                          |
| `crates/mimz-core/tests/failure_hook.rs`            |        1 | crate integration                                                                                          |
| `tests/cli.rs`                                      |       38 | workspace integration (runs the binary)                                                                    |
| `tests/compile_string.rs`                           |       14 | workspace integration (in-process lib)                                                                     |
| `tests/config.rs`                                   |        7 | workspace integration                                                                                      |
| `tests/differential_fuzz.rs`                        |        9 | workspace integration (generative + Icarus + IR)                                                           |
| `tests/docs_sync.rs`                                |        6 | workspace integration (doc staleness guard)                                                                |
| `tests/errors.rs`                                   |        4 | workspace integration (error fixtures)                                                                     |
| `tests/eval.rs`                                     |       15 | workspace integration                                                                                      |
| `tests/examples.rs`                                 |       13 | workspace integration (golden `.v`)                                                                        |
| `tests/extern.rs`                                   |        5 | workspace integration                                                                                      |
| `tests/fmt.rs`                                      |        9 | workspace integration                                                                                      |
| `tests/grammar.rs`                                  |       16 | workspace integration                                                                                      |
| `tests/grammar_sync.rs`                             |        6 | workspace integration (spec staleness guard)                                                               |
| `tests/icarus.rs`                                   |       16 | differential (needs `iverilog`)                                                                            |
| `tests/ir_golden.rs`                                |        5 | workspace integration (golden IR-text snapshots)                                                           |
| `tests/ir_power_on.rs`                              |        1 | workspace integration (registers power on at their declared values)                                        |
| `tests/ir_vs_sim.rs`                                |        2 | workspace integration (IR vs the simulator kernel, every example)                                          |
| `tests/verilog_vs_sim.rs`                           |        2 | differential (`mimz compile` in Icarus vs the simulator kernel)                                            |
| `tests/ir_opt_corpus.rs`                            |        1 | workspace integration (IR optimizer over every corpus module; exact skip list pinned)                      |
| `tests/ir_validation.rs`                            |        6 | workspace integration (IR validation-rejection corpus)                                                     |
| `tests/ir_verilog_diff.rs`                          |        1 | workspace integration (IR-emitted Verilog in Icarus vs `ir::exec`, every corpus module; skip list pinned)  |
| `tests/ir_json_corpus.rs`                           |        2 | workspace integration (Yosys JSON for every corpus module: well-formed, and `read_json` + `check -assert`) |
| `tests/ir_json_crosscheck.rs`                       |        1 | workspace integration (JSON vs Verilog flow, whole corpus, Icarus traces; opt-in `MIMZ_CROSSCHECK=1`)      |
| `tests/ir_json_golden.rs`                           |        5 | workspace integration (golden Yosys JSON snapshots, creator line stripped)                                 |
| `tests/ir_verilog_golden.rs`                        |        5 | workspace integration (golden IR-emitted Verilog snapshots, banner line stripped)                          |
| `tests/synth_flow.rs`                               |        7 | workspace integration (Yosys netlist in Icarus vs `ir::exec`; `mimz build` flow; needs the OSS CAD Suite)  |
| `tests/lab_lessons.rs`                              |        1 | workspace integration (lab content gate, site plan W6)                                                     |
| `tests/lsp.rs`                                      |        1 | workspace integration (smoke)                                                                              |
| `tests/morph.rs`                                    |       20 | workspace integration                                                                                      |
| `tests/packages.rs`                                 |        2 | workspace integration                                                                                      |
| `tests/self_determined_regression.rs`               |      116 | workspace integration (BUG-19/20/23/24)                                                                    |
| `tests/showcase.rs`                                 |        6 | workspace integration                                                                                      |
| `tests/sim.rs`                                      |       17 | workspace integration                                                                                      |
| `tests/stdlib.rs`                                   |       11 | workspace integration                                                                                      |
| `tests/test_run.rs`                                 |        9 | workspace integration                                                                                      |
| `tests/translate.rs`                                |       15 | workspace integration                                                                                      |
| `tests/wasm_parity.rs`                              |        2 | workspace integration (CLI vs. WASM)                                                                       |
| **Total**                                           | **1815** |                                                                                                            |

Fixture counts (current): **121** error fixtures (`tests/fixtures/errors/*.mimz`,
plus a `README.md` and the `e0110_support/` helper folder) · **8** grammar
fixtures · **3** extern fixtures · **3** package fixtures · **70** golden
module `.v` outputs + **17** `_tb.v` testbench goldens (**88** `.v` files
total in `tests/golden/`) + **1** `.vcd` ·
**50** Icarus self-checking testbenches · **43** `BASE_EXAMPLES` × 4
flavors + **16** pure-Tamil twins.

---

## Legend - how to read this page

| Term                   | Means                                                                                                                                                                                                                                  |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **lib unit test**      | A `#[cfg(test)] mod tests` block INSIDE the source file it tests. Fast, in-process, sees private items. Most of the suite.                                                                                                             |
| **integration test**   | A file under `tests/`. Compiled as its own crate, so it only sees the PUBLIC API - or shells out to the real `mimz` binary.                                                                                                            |
| **golden file**        | A committed expected output (`tests/golden/*.v`). The test regenerates and byte-compares. Regenerate on purpose with `MIMZ_UPDATE_GOLDENS=1`.                                                                                          |
| **fixture**            | A small input file the test loads (`tests/fixtures/`). Error fixtures declare their expected code in a header comment (`// expect: E0401`).                                                                                            |
| **differential test**  | Runs the SAME design two ways and demands identical results - usually our simulator vs. real `iverilog`/`vvp`. Catches bugs asserts cannot.                                                                                            |
| **completeness guard** | A test that fails when a list and its documentation drift apart (e.g. every error code must own a fixture). It is how this page stays honest.                                                                                          |
| **parametrized loop**  | One `#[test]` that iterates a table (`BASE_EXAMPLES`, `TESTBENCHES`). Adding a table row adds coverage WITHOUT changing the test count.                                                                                                |
| **flavor**             | One of the keyword spellings: `english`, `tanglish`, `tamil`, `mixed`, plus `tamil-pure` (Tamil keywords AND Tamil identifiers).                                                                                                       |
| **E-code / W-code**    | Compile-time diagnostic: `E` fails the build, `W` warns. Catalogs in [`11-checker.md`](11-checker.md) and [`06-diagnostics.md`](06-diagnostics.md).                                                                                    |
| **S-code**             | Run-time diagnostic from `mimz-sim` (after the checker already accepted the program). Catalog in [`13-tooling.md`](13-tooling.md).                                                                                                     |
| **Layer 1/1.5/2/3**    | Icarus depth (`tests/icarus.rs`'s own terms): 1 = every emitted `.v` is valid Verilog, 1.5 = every auto-generated `_tb.v` is too, 2 = a hand-written self-checking testbench passes, 3 = OUR simulator matches Icarus cycle-for-cycle. |

---

## Detailed Breakdown by Category

### Lib Unit Tests

- [`lib-unit/keyword-table.md`](test-map/lib-unit/keyword-table.md) - Keyword table (15 tests)
- [`lib-unit/lexer.md`](test-map/lib-unit/lexer.md) - Lexer (16 tests)
- [`lib-unit/parser.md`](test-map/lib-unit/parser.md) - Parser (122 tests across 15 files)
- [`lib-unit/checker.md`](test-map/lib-unit/checker.md) - Checker (305 tests across 11 files)
- [`lib-unit/widths-pass.md`](test-map/lib-unit/widths-pass.md) - Widths pass internals (5 tests)
- [`lib-unit/transliteration.md`](test-map/lib-unit/transliteration.md) - Transliteration (6 tests)
- [`lib-unit/emitter.md`](test-map/lib-unit/emitter.md) - Emitter (97 tests, excl. translit + testbench rows)
- [`lib-unit/testbench-emitter.md`](test-map/lib-unit/testbench-emitter.md) - Testbench emitter (5 tests)
- [`lib-unit/lint.md`](test-map/lib-unit/lint.md) - Lint (5 tests)
- [`lib-unit/explain.md`](test-map/lib-unit/explain.md) - Explain (3 tests)
- [`lib-unit/translate.md`](test-map/lib-unit/translate.md) - Translate (10 tests)
- [`lib-unit/build.md`](test-map/lib-unit/build.md) - Build: boards, pins, toolchain, flow (22 tests)
- [`lib-unit/config.md`](test-map/lib-unit/config.md) - Config (9 tests)
- [`lib-unit/version.md`](test-map/lib-unit/version.md) - Version (3 tests)
- [`lib-unit/morph.md`](test-map/lib-unit/morph.md) - Morph (14 tests)
- [`lib-unit/pretty.md`](test-map/lib-unit/pretty.md) - Pretty-printer (11 tests)
- [`lib-unit/stdlib.md`](test-map/lib-unit/stdlib.md) - Standard-library routing (5 tests)
- [`lib-unit/hardware-emulation.md`](test-map/lib-unit/hardware-emulation.md) - Hardware-emulation peripherals (42 tests)
- [`lib-unit/source-normalization.md`](test-map/lib-unit/source-normalization.md) - Source normalization (1 test)
- [`lib-unit/ast-lowering.md`](test-map/lib-unit/ast-lowering.md) - AST lowering passes (21 tests)
- [`lib-unit/checker-internals.md`](test-map/lib-unit/checker-internals.md) - Checker internals (consteval 6, drivers 2, names 3)
- [`lib-unit/wide-integers.md`](test-map/lib-unit/wide-integers.md) - Wide integers and width rules (bits 17, wide 18, width_rules 19)

### Crate Integration Tests

- [`crate-integration/sim-errors.md`](test-map/crate-integration/sim-errors.md) - Sim runtime errors (81 tests)
- [`crate-integration/width-rules-conformance.md`](test-map/crate-integration/width-rules-conformance.md) - Width rules conformance (2 tests)

### Workspace Integration Tests

- [`workspace-integration/cli.md`](test-map/workspace-integration/cli.md) - CLI (34 tests)
- [`workspace-integration/compile-string.md`](test-map/workspace-integration/compile-string.md) - Compile string (14 tests)
- [`workspace-integration/config.md`](test-map/workspace-integration/config.md) - Config (7 tests)
- [`workspace-integration/differential-fuzz.md`](test-map/workspace-integration/differential-fuzz.md) - Differential fuzzing (8 tests)
- [`workspace-integration/docs-sync.md`](test-map/workspace-integration/docs-sync.md) - Docs sync (6 tests)
- [`workspace-integration/errors.md`](test-map/workspace-integration/errors.md) - Error fixtures (4 tests)
- [`workspace-integration/eval.md`](test-map/workspace-integration/eval.md) - Eval (15 tests)
- [`workspace-integration/examples.md`](test-map/workspace-integration/examples.md) - Examples (13 tests)
- [`workspace-integration/extern.md`](test-map/workspace-integration/extern.md) - Extern module (5 tests)
- [`workspace-integration/fmt.md`](test-map/workspace-integration/fmt.md) - Fmt (9 tests)
- [`workspace-integration/grammar.md`](test-map/workspace-integration/grammar.md) - Grammar engine (16 tests)
- [`workspace-integration/grammar-sync.md`](test-map/workspace-integration/grammar-sync.md) - Grammar sync (6 tests)
- [`workspace-integration/icarus.md`](test-map/workspace-integration/icarus.md) - Icarus differential (16 tests)
- [`workspace-integration/lsp.md`](test-map/workspace-integration/lsp.md) - LSP (1 test)
- [`workspace-integration/morph.md`](test-map/workspace-integration/morph.md) - Morph (20 tests)
- [`workspace-integration/packages.md`](test-map/workspace-integration/packages.md) - Packages (2 tests)
- [`workspace-integration/self-determined-regression.md`](test-map/workspace-integration/self-determined-regression.md) - Self-determined regression (116 tests)
- [`workspace-integration/showcase.md`](test-map/workspace-integration/showcase.md) - Showcase (6 tests)
- [`workspace-integration/sim.md`](test-map/workspace-integration/sim.md) - Sim (17 tests)
- [`workspace-integration/stdlib.md`](test-map/workspace-integration/stdlib.md) - Stdlib (11 tests)
- [`workspace-integration/test-run.md`](test-map/workspace-integration/test-run.md) - Test run (9 tests)
- [`workspace-integration/translate.md`](test-map/workspace-integration/translate.md) - Translate (15 tests)
- [`workspace-integration/wasm-parity.md`](test-map/workspace-integration/wasm-parity.md) - WASM parity (2 tests)

### Simulator Tests

- [`simulator/combinational.md`](test-map/simulator/combinational.md) - Combinational evaluator (22 tests)
- [`simulator/value-model.md`](test-map/simulator/value-model.md) - Value model + fn-body interpreter (38 tests)
- [`simulator/elaboration.md`](test-map/simulator/elaboration.md) - Elaboration (26 tests)
- [`simulator/kernel.md`](test-map/simulator/kernel.md) - Kernel (35 tests)
- [`simulator/run-vcd-trace.md`](test-map/simulator/run-vcd-trace.md) - Sim runner / VCD / console trace (18 tests)
- [`simulator/playground-runner.md`](test-map/simulator/playground-runner.md) - Playground runner (14 tests)
- [`simulator/test-harness.md`](test-map/simulator/test-harness.md) - Test harness (27 tests)
- [`simulator/sim-integration.md`](test-map/simulator/sim-integration.md) - Sim integration (17 tests)

---

## Changelog of Test-Count Changes

See [`test-map-changelog.md`](test-map/test-map-changelog.md) for the full history of test count changes.
