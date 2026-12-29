//! The Min-Mozhi IR (Phase 2, v1): a typed netlist lowered from the flat
//! `elaborate::Design`. The contract is `spec/07-ir.md`.

pub mod exec;
pub mod failure;
pub mod lower;
pub mod opt;
pub mod parse_line;
pub mod print_line;
pub mod print_sexpr;
pub mod validate;

#[cfg(test)]
mod tests;

use crate::ast::Dir;
use crate::span::Span;
use std::collections::BTreeMap;

/// A single abstract bit in the netlist. Dense, `Copy`, indexes directly
/// into `Module::nets`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NetId(pub u32);

/// An ordered bit-vector — one pin's connection, plus whether this value is
/// interpreted as two's-complement. Index 0 is the LSB, by convention shared
/// with `mimz_core::bits`. `signed` is computed once at construction (a cast,
/// a binary op's result, a sized literal) from the SAME rule
/// `checker::widths::Ty::Signed`/`Ty::Bits` already uses — never re-derived
/// downstream by inspecting the originating `Expr` (see docs/audit/gaps.md
/// GAP-1, "ir::Bits has no signed bit in v1").
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Bits {
    pub nets: Vec<NetId>,
    pub signed: bool,
}

impl Bits {
    pub fn unsigned(nets: Vec<NetId>) -> Self {
        Bits {
            nets,
            signed: false,
        }
    }
    pub fn signed(nets: Vec<NetId>) -> Self {
        Bits { nets, signed: true }
    }
    pub fn width(&self) -> u32 {
        self.nets.len() as u32
    }
    /// The type the width rules take.
    pub fn kind(&self) -> crate::width_rules::Kind {
        crate::width_rules::Kind {
            width: self.width(),
            signed: self.signed,
        }
    }
}

/// Per-net metadata. `name` is `Some(source_name)` when this net
/// corresponds to a real `.mimz` wire/port/reg bit; `None` for a purely
/// synthetic net a lowering pass invented (an intermediate arithmetic
/// result, for instance).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NetInfo {
    pub name: Option<String>,
}

/// Which clock edge a `Dff`/`Mem` write triggers on. Reuses `ast::Edge`'s
/// meaning; kept as a local re-export so `ir` doesn't need `ast::Edge` to
/// stay stable for unrelated reasons.
pub use crate::ast::Edge;

/// v1 cell kinds. Word-level (a cell's pins may be many bits wide) but
/// every pin is still an ordered per-bit `Bits` vector, so adding
/// gate-level (1-bit) cell kinds later is an additive change, not a
/// schema break. See design doc "Rationale for the three cell-kind
/// decisions".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellKind {
    // Lossless arithmetic (ast::BinOp::{Add,Sub,Mul}: result grows).
    Add,
    Sub,
    Mul,
    // Wrapping arithmetic (ast::BinOp::{AddWrap,SubWrap,MulWrap}: keeps width).
    AddWrap,
    SubWrap,
    MulWrap,
    Shl,
    Shr,
    And,
    Or,
    Xor,
    Not,
    RedAnd,
    RedOr,
    RedXor,
    Neg,
    // Equality is sign-agnostic (two's complement patterns compare bit-for-bit),
    // so `Eq`/`Ne` stay unit variants. The ORDERING comparisons are not: the
    // same bit pattern orders differently under two's complement, so each
    // carries the signedness `lower` read off its source operands' own
    // `Bits::signed` (which every value has carried since Task 6).
    Eq,
    Ne,
    Lt {
        signed: bool,
    },
    Le {
        signed: bool,
    },
    Gt {
        signed: bool,
    },
    Ge {
        signed: bool,
    },
    LogicAnd,
    LogicOr,
    LogicNot,
    Mux,
    Concat,
    Slice {
        lo: u32,
        hi: u32,
    },
    Dff {
        clock: NetId,
        edge: Edge,
    },
    /// A register with an asynchronous active-high reset: while the 1-bit
    /// `arst` pin is 1, `q` is `value`; otherwise `q` takes `d` on `edge` of
    /// `clock`. Pins `d`, `q`, `arst`. A synchronous reset has no kind of its
    /// own: it lowers to a `Mux` in front of a plain `Dff`'s `d`.
    Adff {
        clock: NetId,
        edge: Edge,
        value: crate::checker::consteval::ConstVal,
    },
    /// A memory array: `depth` words, each as wide as the `rdata`/`wdata`
    /// pins, seeded to `init` at power-on (carried as cell metadata per the
    /// design doc — a ROM is exactly a `Mem` whose `wen` is tied low, so the
    /// seed value is the whole of its behaviour).
    ///
    /// The single write port (`waddr`/`wdata`/`wen`, plus `clock` when the
    /// memory isn't a ROM) stays an ordinary named pin set in `Cell::pins`.
    /// Read ports do NOT — `pins`' keys are `&'static str`, so numbered
    /// `raddr0`/`raddr1`/... names would need either a small fixed cap of
    /// pre-interned strings or changing the key type everywhere. Instead
    /// each DISTINCT lowered read address gets its own `(raddr, rdata)`
    /// entry here (GAP-1 residual Task 6 — `ir::lower` used to model
    /// exactly one read port per memory and panic on a second, different
    /// address). Unlike `Module::port_declared_widths`, this DOES round-trip
    /// through the text format (`print_line`/`parse_line`/`print_sexpr`) —
    /// it changes cell behaviour, not just an extra validation cross-check.
    Mem {
        depth: u128,
        init: crate::checker::consteval::ConstVal,
        read_ports: Vec<(Bits, Bits)>,
        /// The edge the write port triggers on; ignored for a ROM.
        edge: Edge,
    },
    BlackBox {
        module_name: String,
        /// The real Verilog module name to instantiate (`extern module X =
        /// "Y"`), equal to `module_name` when no alias is given.
        verilog_name: String,
        /// True exactly when the source wrote `= "..."`, even if the alias
        /// equals `module_name`; an aliased name is emitted verbatim, an
        /// un-aliased one is romanized like every other Min-Mozhi name.
        aliased: bool,
        /// The extern's folded parameters for this instance, in declaration
        /// order.
        params: Vec<(String, i128)>,
    },
    /// A compile-time-folded constant (an `ExprKind::Int`/`Bool` literal,
    /// or a synthesized register reset value). Zero input pins, one
    /// `out` pin — modeled as an ordinary cell (not a special net
    /// annotation) so validation's "every read net has a driver" check
    /// needs no special case for constants.
    Const {
        value: crate::checker::consteval::ConstVal,
    },
}

/// One cell: an operation reading some pins and writing others, tagged
/// with the source span it came from (diagnostics/differential-debugging
/// need to point back at real `.mimz` source).
#[derive(Clone, Debug)]
pub struct Cell {
    pub kind: CellKind,
    pub pins: BTreeMap<&'static str, Bits>,
    pub span: Span,
}

/// A fully lowered module: nets, ports, and the cells connecting them.
#[derive(Clone, Debug)]
pub struct Module {
    pub name: String,
    pub ports: Vec<(String, Bits, Dir)>,
    pub cells: Vec<Cell>,
    pub nets: Vec<NetInfo>,
    /// Declared port shape (name, width, direction) for each distinct extern
    /// module a `BlackBox` cell instantiates, keyed by `CellKind::BlackBox`'s
    /// `module_name` — populated by `lower()` from `design.extern_instances`
    /// (Task 11), consumed by `validate`'s black-box-port-shape check. Not
    /// currently round-tripped by the text format (`print_line`/`parse_line`
    /// don't emit/restore it) — a v1 scope boundary: validating a hand-parsed
    /// IR text file's `BlackBox` cells against declared shape is not yet
    /// possible; `validate` skips the check gracefully (no entry = no error)
    /// rather than treating a missing entry as a violation.
    pub extern_decls: std::collections::BTreeMap<String, Vec<(String, u32, crate::ast::Dir)>>,
    /// Every SOURCE-LEVEL signal name (input, output, wire, register Q,
    /// memory read port, extern-instance port net) mapped to the exact `Bits`
    /// it lowered to. Populated by `lower()` from its own resolution table,
    /// which is the only place this is knowable.
    ///
    /// Reconstructing this from `nets` by name does NOT work, and the two
    /// failure modes are silent: `lower()` stamps a wire's name onto only
    /// those of its driver's nets that are still unnamed, so (a) a wire whose
    /// value partly reuses another signal's nets (`wire w = {p, q + 1}`) has
    /// only PART of itself named `w`, and (b) a wire whose driver is a bare
    /// `Ident` gets no nets of its own at all. Anything needing a signal's
    /// real `Bits` — `exec`'s `get_output`, Task 18's differential harness —
    /// must come here, not to a name scan.
    ///
    /// Not round-tripped by the text format (`print_line`/`parse_line` don't
    /// emit/restore it), the same v1 scope boundary as `extern_decls`: a
    /// hand-parsed IR module can only be addressed by port name.
    pub signals: BTreeMap<String, Bits>,
    /// Each OUTPUT port's source-DECLARED width, keyed by port name —
    /// distinct from `ports`' own `Bits::width()`, which is whatever
    /// lowering actually produced (may legitimately differ: see GAP-1's
    /// silent-over-wide-port residual). Populated by `lower()` from
    /// `design.outputs`; not round-tripped by the text format (same v1
    /// scope boundary as `extern_decls`/`signals` above) — a hand-parsed
    /// IR module has no declared width to check against, so `validate`
    /// skips this check when the entry is absent, same pattern as the
    /// black-box-port-shape check.
    pub port_declared_widths: std::collections::BTreeMap<String, u32>,
    /// The register `q` nets that are 1 at power-on; every other one is 0. A
    /// register powers on at its declared reset value. Not round-tripped by
    /// the text format (same v1 scope boundary as `signals`).
    pub power_on_ones: std::collections::BTreeSet<NetId>,
}

impl Module {
    fn alloc_net(&mut self, name: Option<String>) -> NetId {
        let id = NetId(self.nets.len() as u32);
        self.nets.push(NetInfo { name });
        id
    }

    /// Allocates `width` fresh, sequentially-numbered nets, all sharing
    /// `name` (a multi-bit signal's bits all report the same source name;
    /// callers that need per-bit names, e.g. `a[3]`, format at print time,
    /// not here).
    pub(crate) fn alloc_bits(&mut self, width: u32, name: Option<&str>) -> Bits {
        let mut ids = Vec::with_capacity(width as usize);
        for _ in 0..width {
            ids.push(self.alloc_net(name.map(str::to_string)));
        }
        Bits::unsigned(ids)
    }
}

pub use lower::lower;
