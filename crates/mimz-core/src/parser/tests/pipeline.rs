use super::*;
use crate::pretty::type_str;

// ---- `wire p = pipeline(expr, stages = N, clock = c)`, spec/02 section 1.3 ----

fn module_with(wire: &str) -> String {
    format!(
        "module M {{\n  clock clk\n  clock other\n  reset rst\n  in a: bits[8]\n  in b: bits[8]\n  {wire}\n}}\n"
    )
}

fn items(src: &str) -> Vec<ModuleItem> {
    let f = parse_ok(src);
    let TopItem::Module(m) = &f.items[0] else {
        panic!()
    };
    m.items.clone()
}

#[test]
fn a_pipeline_expands_to_stage_registers_one_clocked_block_and_a_wire() {
    let it = items(&module_with(
        "wire p = pipeline(a * b, stages = 3, clock = clk)",
    ));
    let regs: Vec<&str> = it
        .iter()
        .filter_map(|i| match i {
            ModuleItem::Reg { name, .. } => Some(name.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(regs, ["__pipe_p_0", "__pipe_p_1", "__pipe_p_2"]);
    let ons: Vec<&OnBlock> = it
        .iter()
        .filter_map(|i| match i {
            ModuleItem::On(o) => Some(o),
            _ => None,
        })
        .collect();
    assert_eq!(ons.len(), 1);
    assert_eq!(ons[0].clock.name, "clk");
    assert_eq!(ons[0].body.len(), 3);
    // Stage 0 loads the value; each later stage loads the one before it.
    let rhs_name = |s: &SeqStmt| match s {
        SeqStmt::Assign { rhs, .. } => match &rhs.kind {
            ExprKind::Ident(n) => Some(n.clone()),
            _ => None,
        },
        _ => None,
    };
    assert_eq!(rhs_name(&ons[0].body[0]), None); // the expression `a * b`
    assert_eq!(rhs_name(&ons[0].body[1]).as_deref(), Some("__pipe_p_0"));
    assert_eq!(rhs_name(&ons[0].body[2]).as_deref(), Some("__pipe_p_1"));
    // The wire reads the last stage.
    let Some(ModuleItem::Wire { name, init, .. }) = it.last() else {
        panic!("the wire comes last")
    };
    assert_eq!(name.name, "p");
    assert!(matches!(&init.kind, ExprKind::Ident(n) if n == "__pipe_p_2"));
}

#[test]
fn the_stage_registers_reset_to_zero() {
    let it = items(&module_with(
        "wire p = pipeline(a, stages = 2, clock = clk)",
    ));
    for i in &it {
        if let ModuleItem::Reg { reset, .. } = i {
            assert!(matches!(&reset.kind, ExprKind::Int { value, .. } if *value == Bits::Small(0)));
        }
    }
}

#[test]
fn the_type_is_the_written_one_or_inferred_from_the_value() {
    let ty_of = |wire: &str| {
        let it = items(&module_with(wire));
        let Some(ModuleItem::Wire { ty, .. }) = it.last() else {
            panic!()
        };
        type_str(ty)
    };
    assert_eq!(
        ty_of("wire p = pipeline(a * b, stages = 1, clock = clk)"),
        "bits[8 + 8]"
    );
    assert_eq!(
        ty_of("wire p: bits[16] = pipeline(a * b, stages = 1, clock = clk)"),
        "bits[16]"
    );
    // The registers have the wire's type too.
    let it = items(&module_with(
        "wire p = pipeline(a, stages = 1, clock = clk)",
    ));
    assert!(
        it.iter()
            .any(|i| matches!(i, ModuleItem::Reg { ty, .. } if type_str(ty) == "bits[8]"))
    );
}

#[test]
fn the_arguments_may_come_in_either_order_and_name_any_clock() {
    let it = items(&module_with(
        "wire p = pipeline(a, clock = other, stages = 2)",
    ));
    let on = it
        .iter()
        .find_map(|i| match i {
            ModuleItem::On(o) => Some(o),
            _ => None,
        })
        .unwrap();
    assert_eq!(on.clock.name, "other");
}

#[test]
fn all_three_flavors_spell_the_call_the_same() {
    // `kuzhaai` and `குழாய்` are provisional placeholder spellings.
    let eng = items(&module_with(
        "wire p = pipeline(a, stages = 2, clock = clk)",
    ));
    for word in ["kuzhaai", "குழாய்"] {
        let other = items(&module_with(&format!(
            "wire p = {word}(a, stages = 2, clock = clk)"
        )));
        assert_eq!(eng.len(), other.len(), "{word}");
    }
}

fn e1118(wire: &str) -> Vec<Diag> {
    parse_err(&module_with(wire))
}

#[test]
fn a_malformed_pipeline_is_e1118_with_a_help_line() {
    for wire in [
        "wire p = pipeline(a, stages = 3)",                // no clock
        "wire p = pipeline(a, clock = clk)",               // no stages
        "wire p = pipeline(a, stages = 0, clock = clk)",   // none is not a pipeline
        "wire p = pipeline(a, stages = 999, clock = clk)", // over the cap
        "wire p = pipeline(a, stages = n, clock = clk)",   // not a plain number
        "wire p = pipeline(a, stages = 2, stages = 3, clock = clk)",
        "wire p = pipeline(a, depth = 2, clock = clk)", // unknown argument
        "wire p = (pipeline(a, stages = 2, clock = clk))", // not the whole value
        "wire p = 1 + pipeline(a, stages = 2, clock = clk)",
    ] {
        let d = e1118(wire);
        assert!(d.iter().any(|d| d.code == Some("E1118")), "`{wire}`: {d:?}");
        assert!(d.iter().all(|d| d.help.is_some()), "`{wire}`: {d:?}");
    }
}

#[test]
fn a_bad_pipeline_does_not_swallow_the_next_line() {
    let d = parse_err(&module_with(
        "wire p = pipeline(a, stages = 0, clock = clk)\n  wire q = pipeline(b, stages = 0, clock = clk)",
    ));
    assert_eq!(d.len(), 2, "{d:?}");
}

#[test]
fn a_pipeline_works_inside_a_repeat_body_item_list() {
    // The expansion is spliced in front of the wire wherever items are parsed.
    let it = items(&module_with(
        "repeat i: 0..2 {\n    wire p = pipeline(a, stages = 1, clock = clk)\n  }",
    ));
    let ModuleItem::Repeat(r) = it.last().unwrap() else {
        panic!("last item is the repeat")
    };
    assert_eq!(r.items.len(), 3, "reg + on + wire");
}
