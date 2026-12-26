use super::*;

#[test]
fn module_const_folds_in_widths_and_emits_no_hardware() {
    let v = emit_src(
        "module M {\n  const N: int = 3\n  out y: bits[N]\n  repeat i: 0..N {\n    y[i] = 0\n  }\n}\n",
    );
    assert!(
        v.contains("[(3)-1:0] y"),
        "const N folds to 3 in the port width"
    );
    assert!(v.contains("assign y[2] = 0;"), "0..N runs to N-1");
    assert!(
        !v.contains("[(N)"),
        "the symbolic const name must not survive into widths"
    );
}

#[test]
fn tamil_identifiers_emit_as_romanized_verilog() {
    // Identifiers only — பதிவேடு etc. are KEYWORD spellings
    // (keywords.toml) and can never be identifiers.
    let v = emit_src_translit(
        "module விளக்கு {\n  clock மணி\n  reset மீள்\n  out ஒளி: bit\n  reg சுடர்: bit = 0\n  on rise(மணி) {\n    சுடர் <- !சுடர்\n  }\n  ஒளி = சுடர்\n}\n",
    );
    assert!(
        v.contains("module villakku ("),
        "module name romanizes:\n{v}"
    );
    assert!(v.contains("input wire manni"), "clock romanizes");
    assert!(v.contains("output wire olli"), "output romanizes");
    assert!(v.contains("reg sutar;"), "reg romanizes:\n{v}");
    assert!(
        v.contains("always @(posedge manni)"),
        "the on-block clock uses the SAME romanization"
    );
    // Only the generator banner COMMENT may carry Tamil; every line
    // of actual Verilog must be pure ASCII.
    for line in v.lines().filter(|l| !l.starts_with("//")) {
        assert!(line.is_ascii(), "non-ASCII outside a comment: {line}");
    }
}

#[test]
fn colliding_romanizations_get_suffixes_and_ascii_names_are_safe() {
    // ந and ன both romanize to `n`; the user also owns plain ASCII
    // `nii` — first-seen Tamil name takes `nii_2`, the second `nii_3`.
    let v = emit_src_translit(
        "module M {\n  in nii: bit\n  in நீ: bit\n  in னீ: bit\n  out y: bit\n  y = nii ^ நீ ^ னீ\n}\n",
    );
    assert!(v.contains("input wire nii,"), "the ASCII name is untouched");
    assert!(v.contains("nii_2"), "first Tamil clash gets _2:\n{v}");
    assert!(v.contains("nii_3"), "second Tamil clash gets _3:\n{v}");
}

#[test]
fn every_reserved_word_is_renamed_when_used_as_a_port_name() {
    use crate::backend::{SYSTEMVERILOG_KEYWORDS, VERILOG_KEYWORDS};
    let mut checked = 0;
    for word in VERILOG_KEYWORDS.iter().chain(SYSTEMVERILOG_KEYWORDS) {
        let src = format!("module M {{\n  in {word}: bit\n  out y: bit\n  y = {word}\n}}\n");
        // Words Min-Mozhi keeps for itself never reach the emitter.
        if lexer::lex(&src)
            .ok()
            .and_then(|t| parser::parse(t).ok())
            .is_none()
        {
            continue;
        }
        let v = emit_src_translit(&src);
        assert!(v.contains(&format!("input wire {word}_")), "{word}:\n{v}");
        checked += 1;
    }
    assert!(checked > 200, "only {checked} words reached the emitter");
}

#[test]
fn two_names_that_join_into_a_keyword_are_kept_apart() {
    let v = emit_src_translit(
        "bundle B {\n  eventually: bit\n}\n\
         module M {\n  in s: B\n  out y: bit\n  y = s.eventually\n}\n",
    );
    assert!(v.contains("input wire s__eventually"), "{v}");
}

#[test]
fn a_bundle_signal_named_like_a_keyword_keeps_its_port_names() {
    let v = emit_src_translit(
        "bundle B {\n  z: bit\n}\n\
         module M {\n  in table: B\n  out y: bit\n  y = table.z\n}\n",
    );
    assert!(v.contains("input wire table_z"), "{v}");
}

#[test]
fn an_instance_named_like_a_keyword_is_renamed() {
    let v = emit_src_translit(
        "module S {\n  in a: bit\n  out z: bit\n  z = a\n}\n\
         module M {\n  in a: bit\n  out y: bit\n  let always = S() { a: a }\n  y = always.z\n}\n",
    );
    assert!(v.contains("S always_ ("), "{v}");
}

/// BUG-120: `extend` of a named constant has a width inside a concatenation.
#[test]
fn extend_of_a_named_constant_compiles_inside_a_concatenation() {
    let v = emit_src(
        "module M {\n  const K: int = 3\n  in a: bit\n  out y: bits[5]\n  y = { a, extend(K + 1, 4) }\n}\n",
    );
    assert!(
        v.contains("wire [3:0]"),
        "the constant gets a sized wire: {v}"
    );
}
