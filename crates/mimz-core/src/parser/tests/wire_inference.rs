use super::*;
use crate::lexer::token::Flavor;
use crate::pretty::{Order, pretty_print, type_str};

// ---- `wire name = expr` (no `: type`), spec/02 section 1.3 ----

/// A module with a few signals above the wire under test.
fn module_with(wire: &str) -> String {
    format!(
        "module M(W: int = 8) {{\n  in a: bits[W]\n  in b: bits[W]\n  in s: signed[W]\n  in t: signed[W]\n  in f: bit\n  mem m: signed[4][16] = 0\n  {wire}\n}}\n"
    )
}

/// The type the parser filled in for the last wire of `module_with(wire)`.
fn inferred(wire: &str) -> String {
    let f = parse_ok(&module_with(wire));
    let TopItem::Module(m) = &f.items[0] else {
        panic!()
    };
    let Some(ModuleItem::Wire { ty, inferred, .. }) = m.items.last() else {
        panic!("last item is not a wire")
    };
    assert!(*inferred, "`{wire}` should be marked inferred");
    type_str(ty)
}

#[test]
fn a_name_takes_its_declared_type() {
    assert_eq!(inferred("wire x = a"), "bits[W]");
    assert_eq!(inferred("wire x = s"), "signed[W]");
    assert_eq!(inferred("wire x = f"), "bit");
}

#[test]
fn lossless_arithmetic_grows_like_the_checker_says() {
    assert_eq!(inferred("wire x = a + b"), "bits[W + 1]");
    assert_eq!(inferred("wire x = a - b"), "bits[W + 1]");
    assert_eq!(inferred("wire x = a * b"), "bits[W + W]");
    // Signed only when both sides are.
    assert_eq!(inferred("wire x = s + t"), "signed[W + 1]");
}

#[test]
fn same_width_operators_keep_the_operand_type() {
    assert_eq!(inferred("wire x = a +% b"), "bits[W]");
    assert_eq!(inferred("wire x = a & b"), "bits[W]");
    assert_eq!(inferred("wire x = ~a"), "bits[W]");
    // A bare number takes the other side's type.
    assert_eq!(inferred("wire x = 1 | a"), "bits[W]");
    assert_eq!(inferred("wire x = min(a, b)"), "bits[W]");
}

#[test]
fn comparisons_reductions_and_logic_are_one_bit() {
    assert_eq!(inferred("wire x = a < b"), "bit");
    assert_eq!(inferred("wire x = a == b"), "bit");
    assert_eq!(inferred("wire x = |a"), "bit");
    assert_eq!(inferred("wire x = f && (a == b)"), "bit");
    assert_eq!(inferred("wire x = nand(a)"), "bit");
}

#[test]
fn joins_slices_casts_and_selects() {
    assert_eq!(inferred("wire x = {a, b}"), "bits[W + W]");
    assert_eq!(inferred("wire x = {4{a}}"), "bits[4 * W]");
    assert_eq!(inferred("wire x = a[3:0]"), "bits[4]");
    assert_eq!(inferred("wire x = a[0]"), "bit");
    assert_eq!(inferred("wire x = extend(a, 12)"), "bits[12]");
    assert_eq!(inferred("wire x = extend(s, 12)"), "signed[12]");
    assert_eq!(inferred("wire x = signed(a)"), "signed[W]");
    assert_eq!(inferred("wire x = unsigned(s)"), "bits[W]");
    assert_eq!(inferred("wire x = abs(s)"), "signed[W + 1]");
    assert_eq!(inferred("wire x = -s"), "signed[W + 1]");
}

#[test]
fn a_memory_read_has_the_element_type() {
    assert_eq!(inferred("wire x = m[3]"), "signed[4]");
}

#[test]
fn if_and_match_take_the_first_branch_with_a_type() {
    assert_eq!(inferred("wire x = if f { a } else { b }"), "bits[W]");
    assert_eq!(inferred("wire x = if f { 0 } else { b }"), "bits[W]");
    assert_eq!(
        inferred("wire x = match a {\n    0 => b\n    _ => a\n  }"),
        "bits[W]"
    );
}

#[test]
fn a_wire_can_use_an_earlier_inferred_wire() {
    let f = parse_ok(&module_with("wire x = a + b\n  wire y = x & x"));
    let TopItem::Module(m) = &f.items[0] else {
        panic!()
    };
    let Some(ModuleItem::Wire { ty, .. }) = m.items.last() else {
        panic!()
    };
    assert_eq!(type_str(ty), "bits[W + 1]");
}

#[test]
fn a_written_type_is_not_marked_inferred() {
    let f = parse_ok(&module_with("wire x: bits[W] = a"));
    let TopItem::Module(m) = &f.items[0] else {
        panic!()
    };
    let Some(ModuleItem::Wire { inferred, .. }) = m.items.last() else {
        panic!()
    };
    assert!(!inferred);
}

/// The E1117 diagnostics of a module with one hopeless wire.
fn e1117(wire: &str) -> Vec<Diag> {
    parse_err(&module_with(wire))
}

#[test]
fn what_cannot_be_inferred_is_e1117_with_a_help_line() {
    for wire in [
        "wire x = 5",          // a bare number has no width
        "wire x = a << 1",     // shift growth is not worked out
        "wire x = later",      // declared below, or not at all
        "wire x = a + 1",      // a number beside arithmetic
        "wire x = a[W - 1:0]", // slice bounds that are not plain numbers
        "wire x = u.q",        // an instance output
        "wire x = m",          // a whole memory
    ] {
        let d = e1117(wire);
        assert_eq!(d.len(), 1, "`{wire}`: {d:?}");
        assert_eq!(d[0].code, Some("E1117"), "`{wire}`");
        assert!(
            d[0].help
                .as_deref()
                .unwrap_or("")
                .contains("write the type"),
            "`{wire}` help: {:?}",
            d[0].help
        );
    }
}

#[test]
fn a_failed_inference_does_not_swallow_the_next_line() {
    let d = parse_err(&module_with("wire x = 5\n  wire y = 6"));
    assert_eq!(d.len(), 2, "both bad wires are reported: {d:?}");
}

#[test]
fn an_inferred_wire_prints_without_its_type_and_reparses_the_same() {
    let src = module_with("wire x = a + b\n  wire y: bits[W] = a");
    let f = parse_ok(&src);
    let out = pretty_print(&f, Flavor::English, Order::Code);
    assert!(out.contains("wire x = a + b"), "{out}");
    assert!(out.contains("wire y: bits[W] = a"), "{out}");
    let again = pretty_print(&parse_ok(&out), Flavor::English, Order::Code);
    assert_eq!(out, again);
}

#[test]
fn lossless_add_takes_the_wider_operand() {
    let src = "module M {\n  in a: bits[4]\n  in b: bits[6]\n  out y: bits[7]\n  \
               wire x = a + b\n  y = x\n}\n";
    let f = parse_ok(src);
    let TopItem::Module(m) = &f.items[0] else {
        panic!()
    };
    let ty = m.items.iter().find_map(|i| match i {
        ModuleItem::Wire { ty, .. } => Some(type_str(ty)),
        _ => None,
    });
    assert_eq!(ty.as_deref(), Some("bits[6 + 1]"));
    crate::checker::check(std::slice::from_ref(&f)).expect("the inferred width checks");
}
