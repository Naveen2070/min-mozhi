//! Synthesis backends (synthesis v1 design, section 3): pure functions from
//! a validated, optimized `ir::Module` to the text a synthesis tool reads.
//! No file or process access; `mimz build` (shell crate) does the I/O.

pub mod json;
pub mod verilog;

#[cfg(test)]
mod json_tests;
#[cfg(test)]
mod tests;

use crate::ast::Dir;
use crate::emit_verilog::ProjectNames;
use crate::emit_verilog::translit::NameAllocator;
use crate::ir::{Bits, Cell, CellKind, Module, NetId};
use std::collections::{HashMap, HashSet};

/// Where a net's value comes from: bit `bit` of input port `port`, or bit
/// `bit` of cell `cell`'s output pin `pin` (`rdataN` for a memory read port).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Port { port: usize, bit: u32 },
    Cell { cell: usize, pin: String, bit: u32 },
}

/// A cell's output pins: `out`/`q` for ordinary cells, `rdataN` for a
/// memory's read ports, a black box's declared outputs.
pub(crate) fn output_pins<'a>(m: &'a Module, cell: &'a Cell) -> Vec<(String, &'a Bits)> {
    match &cell.kind {
        CellKind::Mem { read_ports, .. } => read_ports
            .iter()
            .enumerate()
            .map(|(i, (_, rdata))| (format!("rdata{i}"), rdata))
            .collect(),
        CellKind::BlackBox { module_name, .. } => {
            let decl = m.extern_decls.get(module_name).unwrap_or_else(|| {
                crate::ir::failure::limitation(format!(
                    "black box `{module_name}` has no declared ports (IR parsed from text?)"
                ))
            });
            decl.iter()
                .filter(|(_, _, dir)| *dir == Dir::Out)
                .filter_map(|(n, _, _)| cell.pins.get(n.as_str()).map(|b| (n.clone(), b)))
                .collect()
        }
        _ => cell
            .pins
            .iter()
            .filter(|(p, _)| matches!(**p, "out" | "q"))
            .map(|(p, b)| (p.to_string(), b))
            .collect(),
    }
}

/// The driver of every driven net (`validate` guarantees one per read net).
pub(crate) fn drivers(m: &Module) -> HashMap<NetId, Source> {
    let mut d = HashMap::new();
    for (port, (_, bits, dir)) in m.ports.iter().enumerate() {
        if *dir == Dir::In {
            for (bit, n) in bits.nets.iter().enumerate() {
                d.insert(
                    *n,
                    Source::Port {
                        port,
                        bit: bit as u32,
                    },
                );
            }
        }
    }
    for (cell, c) in m.cells.iter().enumerate() {
        for (pin, bits) in output_pins(m, c) {
            for (bit, n) in bits.nets.iter().enumerate() {
                d.insert(
                    *n,
                    Source::Cell {
                        cell,
                        pin: pin.clone(),
                        bit: bit as u32,
                    },
                );
            }
        }
    }
    d
}

/// Every reserved word of IEEE 1364-2005 (Annex B), sorted, plus `wone`,
/// which Icarus also reserves.
#[rustfmt::skip]
pub(crate) const VERILOG_KEYWORDS: &[&str] = &[
    "always", "and", "assign", "automatic", "begin", "buf", "bufif0", "bufif1",
    "case", "casex", "casez", "cell", "cmos", "config", "deassign", "default",
    "defparam", "design", "disable", "edge", "else", "end", "endcase",
    "endconfig", "endfunction", "endgenerate", "endmodule", "endprimitive",
    "endspecify", "endtable", "endtask", "event", "for", "force", "forever",
    "fork", "function", "generate", "genvar", "highz0", "highz1", "if",
    "ifnone", "incdir", "include", "initial", "inout", "input", "instance",
    "integer", "join", "large", "liblist", "library", "localparam",
    "macromodule", "medium", "module", "nand", "negedge", "nmos", "nor",
    "noshowcancelled", "not", "notif0", "notif1", "or", "output", "parameter",
    "pmos", "posedge", "primitive", "pull0", "pull1", "pulldown", "pullup",
    "pulsestyle_ondetect", "pulsestyle_onevent", "rcmos", "real", "realtime",
    "reg", "release", "repeat", "rnmos", "rpmos", "rtran", "rtranif0",
    "rtranif1", "scalared", "showcancelled", "signed", "small", "specify",
    "specparam", "strong0", "strong1", "supply0", "supply1", "table", "task",
    "time", "tran", "tranif0", "tranif1", "tri", "tri0", "tri1", "triand",
    "trior", "trireg", "unsigned", "use", "uwire", "vectored", "wait", "wand",
    "weak0", "weak1", "while", "wire", "wone", "wor", "xnor", "xor",
];

/// The words IEEE 1800-2023 (SystemVerilog) adds to the list above, sorted.
/// Legal Verilog names, but a tool reading a `.v` file as SystemVerilog
/// rejects them.
#[rustfmt::skip]
pub(crate) const SYSTEMVERILOG_KEYWORDS: &[&str] = &[
    "accept_on", "alias", "always_comb", "always_ff", "always_latch", "assert",
    "assume", "before", "bind", "bins", "binsof", "bit", "break", "byte",
    "chandle", "checker", "class", "clocking", "const", "constraint", "context",
    "continue", "cover", "covergroup", "coverpoint", "cross", "dist", "do",
    "endchecker", "endclass", "endclocking", "endgroup", "endinterface",
    "endpackage", "endprogram", "endproperty", "endsequence", "enum",
    "eventually", "expect", "export", "extends", "extern", "final",
    "first_match", "foreach", "forkjoin", "global", "iff", "ignore_bins",
    "illegal_bins", "implements", "implies", "import", "inside", "int",
    "interconnect", "interface", "intersect", "join_any", "join_none", "let",
    "local", "logic", "longint", "matches", "modport", "nettype", "new",
    "nexttime", "null", "package", "packed", "priority", "program", "property",
    "protected", "pure", "rand", "randc", "randcase", "randsequence", "ref",
    "reject_on", "restrict", "return", "s_always", "s_eventually", "s_nexttime",
    "s_until", "s_until_with", "sequence", "shortint", "shortreal", "soft",
    "solve", "static", "string", "strong", "struct", "super", "sync_accept_on",
    "sync_reject_on", "tagged", "this", "throughout", "timeprecision",
    "timeunit", "type", "typedef", "union", "unique", "unique0", "until",
    "until_with", "untyped", "var", "virtual", "void", "wait_order", "weak",
    "wildcard", "with", "within",
];

/// A word the emitted code must not use as a name.
pub(crate) fn is_reserved_word(s: &str) -> bool {
    VERILOG_KEYWORDS.contains(&s) || SYSTEMVERILOG_KEYWORDS.contains(&s)
}

/// A legal, unique Verilog identifier for `name`: Tamil romanized with the
/// AST emitter's scheme, other illegal characters `_`, a leading digit
/// prefixed `_`, a reserved word suffixed `_`, then `_1`, `_2`, ... until
/// unused in `used`.
pub fn legal_name(name: &str, used: &mut HashSet<String>) -> String {
    let romanized = crate::emit_verilog::translit::romanize(name);
    let mut s: String = romanized
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    if is_reserved_word(&s) {
        s.push('_');
    }
    let mut candidate = s.clone();
    let mut k = 1;
    while !used.insert(candidate.clone()) {
        candidate = format!("{s}_{k}");
        k += 1;
    }
    candidate
}

/// A top-level port's spelling. With a project map it is the spelling `mimz
/// compile` writes, so a name copied from that output works in a PCF; a
/// keyword or a clash with an earlier name falls back to [`legal_name`]. Both
/// backends use this, so one PCF fits either netlist.
pub(crate) fn spell_port(
    project: Option<&ProjectNames>,
    used: &mut HashSet<String>,
    n: &str,
) -> String {
    if let Some(p) = project {
        let s = p.get(n);
        let plain = s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !s.starts_with(|c: char| c.is_ascii_digit())
            && !is_reserved_word(&s);
        if plain && used.insert(s.clone()) {
            return s;
        }
    }
    legal_name(n, used)
}

/// How a black box's module, parameters and pins are spelled in a netlist.
pub(crate) struct ExternSpelling {
    /// The module the netlist instantiates (an explicit `= "alias"` verbatim).
    pub verilog_name: String,
    /// Parameter names, in the cell's parameter order.
    pub params: Vec<String>,
    /// Pin spelling, keyed by IR pin name.
    pub pins: HashMap<&'static str, String>,
}

/// Spells the Min-Mozhi-facing names (module, parameters, pins) exactly as the
/// AST emitter does, with the same allocator (romanized, `_2` on a clash,
/// reserved words avoided), so the user's companion `.v` matches every path.
/// An explicit `= "alias"` is kept verbatim. Allocation order is the AST
/// pass's: module, parameters, then ports in declaration order (the IR keeps
/// ports only in `extern_decls`, so a clock/reset, which it lacks, comes last).
pub(crate) fn extern_spelling(
    m: &Module,
    cell: &Cell,
    project: Option<&ProjectNames>,
) -> ExternSpelling {
    let CellKind::BlackBox {
        module_name,
        verilog_name,
        aliased,
        params,
    } = &cell.kind
    else {
        unreachable!("extern_spelling is only called for a BlackBox cell")
    };
    let declared: Vec<&str> = m
        .extern_decls
        .get(module_name)
        .map(|d| d.iter().map(|(n, ..)| n.as_str()).collect())
        .unwrap_or_default();
    let mut pin_order: Vec<&'static str> = cell
        .pins
        .keys()
        .copied()
        .filter(|n| declared.contains(n))
        .collect();
    // Declaration order, not the pin map's alphabetical order.
    pin_order.sort_by_key(|n| declared.iter().position(|d| d == n));
    pin_order.extend(cell.pins.keys().filter(|p| !declared.contains(*p)));
    // With a project name map (`mimz build`) the spelling is exactly
    // `mimz compile`'s; without one, allocate among this extern's names.
    let mut names = NameAllocator::new();
    for n in std::iter::once(module_name.as_str())
        .chain(params.iter().map(|(n, _)| n.as_str()))
        .chain(pin_order.iter().copied())
    {
        names.claim(n);
    }
    let mut spell = |n: &str| match project {
        Some(p) => p.get(n),
        None => names.allocate(n),
    };
    let module_v = spell(module_name);
    let params = params.iter().map(|(n, _)| spell(n)).collect();
    let pins = pin_order.iter().map(|p| (*p, spell(p))).collect();
    ExternSpelling {
        verilog_name: if *aliased {
            verilog_name.clone()
        } else {
            module_v
        },
        params,
        pins,
    }
}

/// The source name when every net of the vector carries the same one, else
/// `c<idx>_<kind>` (`_<pin>` added for multi-output cells).
pub(crate) fn base_name(m: &Module, c: usize, cell: &Cell, pin: &str, bits: &Bits) -> String {
    let name_of = |n: &NetId| m.nets[n.0 as usize].name.as_deref();
    if let Some(first) = bits.nets.first().and_then(name_of)
        && bits.nets.iter().all(|n| name_of(n) == Some(first))
    {
        return first.to_string();
    }
    let kind: String = format!("{:?}", cell.kind)
        .chars()
        .take_while(|ch| ch.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    if pin == "out" || pin == "q" {
        format!("c{c}_{kind}")
    } else {
        format!("c{c}_{kind}_{pin}")
    }
}

/// The power-on value of a register's `q`, most significant bit first.
pub(crate) fn power_on_bits(m: &crate::ir::Module, bits: &crate::ir::Bits) -> String {
    bits.nets
        .iter()
        .rev()
        .map(|n| {
            if m.power_on_ones.contains(n) {
                '1'
            } else {
                '0'
            }
        })
        .collect()
}
