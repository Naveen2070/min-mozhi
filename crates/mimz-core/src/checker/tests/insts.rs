use super::*;

// ---- instantiation completeness (E0302) -----------------------------------

const FA2: &str = "module FA {\n  in a: bit\n  in b: bit\n  out s: bit\n  s = a ^ b\n}\n";

#[test]
fn unconnected_input_is_e0302_naming_it() {
    let src = format!(
        "{FA2}module M {{\n  in x: bit\n  out y: bit\n  let u = FA() {{ a: x }}\n  y = u.s\n}}\n"
    );
    let d = first_err(&src, "E0302");
    assert!(d.msg.contains('b'), "names the missing input: {}", d.msg);
}

#[test]
fn several_unconnected_inputs_are_listed_in_one_error() {
    let src = format!("{FA2}module M {{\n  out y: bit\n  let u = FA() {{}}\n  y = u.s\n}}\n");
    let d = first_err(&src, "E0302");
    assert!(d.msg.contains('a') && d.msg.contains('b'));
}

#[test]
fn clock_and_reset_ports_may_be_omitted() {
    let src = "module Tick {\n  clock clk\n  reset rst\n  out q: bit\n  reg v: bit = 0\n  on rise(clk) {\n    v <- !v\n  }\n  q = v\n}\nmodule M {\n  clock clk\n  reset rst\n  out y: bit\n  let u = Tick() {}\n  y = u.q\n}\n";
    check_one(src).expect("clock/reset connect implicitly by name — never E0302");
}

// ---- implicit clock/reset needs a same-named parent signal (E0304) --------

const TICK: &str = "module Tick {\n  clock clk\n  reset rst\n  out q: bit\n  reg v: bit = 0\n  on rise(clk) {\n    v <- !v\n  }\n  q = v\n}\n";

#[test]
fn omitted_clock_with_no_parent_signal_is_e0304() {
    let src = format!(
        "{TICK}module M {{\n  clock sysclk\n  reset rst\n  out y: bit\n  let u = Tick() {{}}\n  y = u.q\n}}\n"
    );
    let d = first_err(&src, "E0304");
    assert!(
        d.msg.contains("`clk`") && d.msg.contains("`Tick`"),
        "names the clock and the child: {}",
        d.msg
    );
}

#[test]
fn omitted_reset_with_no_parent_signal_is_e0304() {
    let src = format!(
        "{TICK}module M {{\n  clock clk\n  reset nrst\n  out y: bit\n  let u = Tick() {{}}\n  y = u.q\n}}\n"
    );
    let d = first_err(&src, "E0304");
    assert!(d.msg.contains("`rst`"), "names the reset: {}", d.msg);
}

#[test]
fn omitted_extern_clock_with_no_parent_signal_is_e0304() {
    let src = "extern module Pll {\n  clock clk_in\n  out clk_out: bit\n}\nmodule Top {\n  clock sysclk\n  out o: bit\n  let u = Pll() {}\n  o = u.clk_out\n}\n";
    let d = first_err(src, "E0304");
    assert!(d.msg.contains("`clk_in`"), "names the clock: {}", d.msg);
}

#[test]
fn omitted_clock_named_like_a_parent_const_is_e0304() {
    let src = format!(
        "{TICK}module M {{\n  const clk: int = 1\n  clock sysclk\n  reset rst\n  out y: bit\n  let u = Tick() {{}}\n  y = u.q\n}}\n"
    );
    first_err(&src, "E0304");
}

#[test]
fn explicitly_connected_clock_needs_no_parent_namesake() {
    let src = format!(
        "{TICK}module M {{\n  clock sysclk\n  reset rst\n  out y: bit\n  let u = Tick() {{ clk: sysclk }}\n  y = u.q\n}}\n"
    );
    check_one(&src).expect("an explicit connection is never E0304");
}

#[test]
fn connecting_an_input_twice_is_e0302() {
    let src = format!(
        "{FA2}module M {{\n  in x: bit\n  out y: bit\n  let u = FA() {{ a: x, a: x, b: x }}\n  y = u.s\n}}\n"
    );
    let d = first_err(&src, "E0302");
    assert!(d.msg.contains("twice"));
}

// ---- instance-array index range (E0415, BUG-78) -----------------------------

const PASS: &str = "module Pass {\n  in x: bit\n  out y: bit\n  y = x\n}\n";

#[test]
fn reading_an_instance_slot_below_the_array_is_e0415() {
    // `s[i - 1]` at `i == 0` is `s[-1]`, which `repeat i: 0..4` never declares.
    let src = format!(
        "{PASS}module Top {{\n  in a: bits[4]\n  out o: bits[4]\n  repeat i: 0..4 {{\n    let s[i] = Pass() {{ x: a[i] }}\n    o[i] = if a[3] {{ 0 }} else {{ s[i - 1].y }}\n  }}\n}}\n"
    );
    let d = first_err(&src, "E0415");
    assert!(d.msg.contains("s[-1]"), "names the slot: {}", d.msg);
}

#[test]
fn reading_an_instance_slot_past_the_array_is_e0415() {
    let src = format!(
        "{PASS}module Top {{\n  in a: bits[4]\n  out o: bits[4]\n  repeat i: 0..4 {{\n    let s[i] = Pass() {{ x: a[i] }}\n    o[i] = s[i + 1].y\n  }}\n}}\n"
    );
    assert!(any_code(&src, "E0415"));
}

#[test]
fn reading_an_instance_slot_in_range_is_accepted() {
    // Each bit reads its own slot, and bit 0 reads nothing below it.
    let src = format!(
        "{PASS}module Top {{\n  in a: bits[4]\n  out o: bits[4]\n  repeat i: 0..4 {{\n    let s[i] = Pass() {{ x: a[i] }}\n    o[i] = s[i].y\n  }}\n}}\n"
    );
    assert!(check_one(&src).is_ok(), "{:?}", check_one(&src).err());
}

#[test]
fn an_instance_slot_declared_later_in_the_loop_is_still_in_range() {
    // Reading `s[i + 1]` is fine for the slots that exist; declaration order
    // inside the module does not matter.
    let src = format!(
        "{PASS}module Top {{\n  in a: bits[4]\n  out o: bits[3]\n  repeat i: 0..3 {{\n    o[i] = s[i + 1].y\n  }}\n  repeat j: 0..4 {{\n    let s[j] = Pass() {{ x: a[j] }}\n  }}\n}}\n"
    );
    assert!(check_one(&src).is_ok(), "{:?}", check_one(&src).err());
}

#[test]
fn a_foreach_range_instance_array_is_checked_too() {
    let src = format!(
        "{PASS}module Top {{\n  in a: bits[4]\n  out o: bits[4]\n  foreach i in 0..4 {{\n    let s[i] = Pass() {{ x: a[i] }}\n    o[i] = if a[3] {{ 0 }} else {{ s[i - 1].y }}\n  }}\n}}\n"
    );
    assert!(any_code(&src, "E0415"));
}

#[test]
fn a_dead_branch_under_a_constant_condition_may_name_a_missing_slot() {
    // The ripple-adder idiom: the `else` arm is never taken at `i == 0`.
    let src = format!(
        "{PASS}module Top {{\n  in a: bits[4]\n  in cin: bit\n  out o: bits[4]\n  repeat i: 0..4 {{\n    let s[i] = Pass() {{ x: if i == 0 {{ cin }} else {{ s[i - 1].y }} }}\n    o[i] = s[i].y\n  }}\n}}\n"
    );
    assert!(check_one(&src).is_ok(), "{:?}", check_one(&src).err());
}

#[test]
fn an_instance_index_cannot_use_a_parameter() {
    let src = "module Pass {\n  in x: bit\n  out y: bit\n  y = x\n}\n\
               module M(K: int = 0) {\n  in a: bits[4]\n  out o: bit\n\
               \x20 repeat i: 0..4 {\n    let s[i] = Pass() { x: a[i] }\n  }\n\
               \x20 o = if K == 0 { a[0] } else { s[K].y }\n}\n";
    let diags = check_one(src).unwrap_err();
    assert!(diags.iter().any(|d| d.code == Some("E0415")), "{diags:?}");
}

#[test]
fn a_repeat_variable_shadowing_a_parameter_may_index_instances() {
    let src = "module Pass {\n  in x: bit\n  out y: bit\n  y = x\n}\n\
               module M(i: int = 3) {\n  in a: bits[4]\n  out o: bits[4]\n\
               \x20 repeat i: 0..4 {\n    let s[i] = Pass() { x: a[i] }\n    o[i] = s[i].y\n  }\n}\n";
    check_one(src).expect("`i` here is the repeat variable");
}
