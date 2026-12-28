//! IR -> Yosys JSON netlist (synthesis v1, phase 2; design in
//! `docs/plan/phase-2-yosys-json-backend.md`). A second backend from the same
//! IR as [`super::verilog`], read by Yosys with `read_json`.
//!
//! Every pin is an explicit list of bits, so nothing depends on a target
//! language's implicit width or sign rules: an operand is extended here, in
//! the connection list, to the width its cell computes at. IR net `n` is JSON
//! bit `n + 2`; a constant bit is the string `"0"` or `"1"`, so `Const`,
//! `Concat` and `Slice` need no cell at all (their outputs are re-wired).
//!
//! Yosys `$mux` is `Y = S ? B : A`, the opposite operand order from the IR's
//! `Mux` (which picks `a` when `sel` is 1); the mapping swaps them.

use super::verilog::Emitted;
use super::{Source, base_name, drivers, extern_spelling, legal_name, output_pins, spell_port};
use crate::ast::{Dir, Edge};
use crate::checker::consteval::ConstVal;
use crate::emit_verilog::ProjectNames;
use crate::ir::{Bits, Cell, CellKind, Module, NetId};
use std::collections::{HashMap, HashSet};

/// Deepest memory emitted, the same cap as the Verilog backend: a deeper one
/// cannot fit an iCE40 and would only make the netlist (and Yosys) huge.
const MAX_MEM_DEPTH: u128 = 1 << 16;

/// Emits a validated, flat `module` as a Yosys JSON netlist. An unsupported
/// construct is reported with `ir::failure::limitation`.
pub fn emit(module: &Module) -> Emitted {
    emit_impl(module, None)
}

/// Like [`emit`], with the project-wide name map `mimz compile` uses, so port
/// and extern names match the Verilog backend's exactly.
pub fn emit_with_names(module: &Module, names: &ProjectNames) -> Emitted {
    emit_impl(module, Some(names))
}

fn emit_impl(module: &Module, project: Option<&ProjectNames>) -> Emitted {
    JsonEmitter {
        project,
        m: module,
        drivers: drivers(module),
        used: HashSet::new(),
        used_cells: HashSet::new(),
        memo: HashMap::new(),
        next_net: module.nets.len() as u32 + 2,
        cells: Vec::new(),
        netnames: Vec::new(),
    }
    .run()
}

// ---------------------------------------------------------------- JSON text

/// A JSON value, kept in insertion order so the output is deterministic.
enum J {
    Int(i64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn s(v: impl Into<String>) -> J {
        J::Str(v.into())
    }

    /// Objects shallower than `INLINE_FROM` get a line per member; deeper ones
    /// (a cell's parameter and connection maps) stay on one line.
    fn write(&self, out: &mut String, depth: usize) {
        const INLINE_FROM: usize = 4;
        match self {
            J::Int(i) => out.push_str(&i.to_string()),
            J::Str(s) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            J::Arr(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    v.write(out, depth + 1);
                }
                out.push(']');
            }
            J::Obj(o) if depth < INLINE_FROM && !o.is_empty() => {
                out.push_str("{\n");
                for (i, (k, v)) in o.iter().enumerate() {
                    out.push_str(&"  ".repeat(depth + 1));
                    J::s(k.as_str()).write(out, depth + 1);
                    out.push_str(": ");
                    v.write(out, depth + 1);
                    out.push_str(if i + 1 < o.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(depth));
                out.push('}');
            }
            J::Obj(o) => {
                out.push('{');
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    J::s(k.as_str()).write(out, depth + 1);
                    out.push_str(": ");
                    v.write(out, depth + 1);
                }
                out.push('}');
            }
        }
    }
}

// --------------------------------------------------------------------- bits

/// One bit of a connection: a net, or a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bit {
    Net(u32),
    Zero,
    One,
    /// An undefined bit: the clock of an asynchronous memory read port.
    X,
}

impl Bit {
    fn j(self) -> J {
        match self {
            Bit::Net(n) => J::Int(i64::from(n)),
            Bit::Zero => J::s("0"),
            Bit::One => J::s("1"),
            Bit::X => J::s("x"),
        }
    }
    fn konst(b: bool) -> Bit {
        if b { Bit::One } else { Bit::Zero }
    }
}

fn bits_j(bits: &[Bit]) -> J {
    J::Arr(bits.iter().map(|b| b.j()).collect())
}

/// An integer parameter: 32 binary digits, MSB first, as Yosys writes them.
fn int_param(v: u32) -> J {
    J::s(format!("{v:032b}"))
}

/// The bits of `cv` resized to `width`, LSB first (`ir::exec`'s reading).
fn const_bits(cv: &ConstVal, width: u32) -> Vec<bool> {
    let v = crate::value::from_const_at_width(cv, width, false);
    let limbs = crate::bits::to_limbs(&v.bits, width);
    (0..width).map(|i| crate::wide::bit_at(&limbs, i)).collect()
}

/// Binary string, MSB first, of an LSB-first bit list.
fn msb_first(bits: &[bool]) -> String {
    bits.iter()
        .rev()
        .map(|b| if *b { '1' } else { '0' })
        .collect()
}

// ------------------------------------------------------------------ emitter

struct JsonEmitter<'a> {
    project: Option<&'a ProjectNames>,
    m: &'a Module,
    drivers: HashMap<NetId, Source>,
    /// Port and wire names (one namespace in Yosys).
    used: HashSet<String>,
    /// Cell names, unique among cells (written with a `$` prefix).
    used_cells: HashSet<String>,
    /// What each net resolves to once `Const`/`Concat`/`Slice` are looked through.
    memo: HashMap<NetId, Bit>,
    /// The next free JSON bit id, for wires the backend invents (memory guards).
    next_net: u32,
    cells: Vec<(String, J)>,
    netnames: Vec<(String, J)>,
}

/// A cell port: name, whether it is an output, and its bits.
type Port<'p> = (&'p str, bool, Vec<Bit>);

impl JsonEmitter<'_> {
    fn run(mut self) -> Emitted {
        let m = self.m;
        let port_names: Vec<String> = m
            .ports
            .iter()
            .map(|(n, _, _)| spell_port(self.project, &mut self.used, n))
            .collect();
        for (c, cell) in m.cells.iter().enumerate() {
            self.cell(c, cell);
        }
        let ports: Vec<(String, J)> = m
            .ports
            .iter()
            .zip(&port_names)
            .map(|((_, bits, dir), name)| {
                let d = if *dir == Dir::In { "input" } else { "output" };
                let bits = self.bits(bits);
                (
                    name.clone(),
                    J::Obj(vec![
                        ("direction".into(), J::s(d)),
                        ("bits".into(), bits_j(&bits)),
                    ]),
                )
            })
            .collect();
        let top = legal_name(&m.name, &mut HashSet::new());
        let creator = format!(
            "mimz {} from the Min-Mozhi IR",
            crate::version::COMPILER_VERSION
        );
        let module = J::Obj(vec![
            (
                "attributes".into(),
                J::Obj(vec![("top".into(), int_param(1))]),
            ),
            ("ports".into(), J::Obj(ports)),
            ("cells".into(), J::Obj(std::mem::take(&mut self.cells))),
            (
                "netnames".into(),
                J::Obj(std::mem::take(&mut self.netnames)),
            ),
        ]);
        let doc = J::Obj(vec![
            ("creator".into(), J::s(creator)),
            ("modules".into(), J::Obj(vec![(top.clone(), module)])),
        ]);
        let mut text = String::new();
        doc.write(&mut text, 0);
        text.push('\n');
        let ports = m
            .ports
            .iter()
            .zip(port_names)
            .map(|((n, b, d), v)| (n.clone(), v, b.width(), *d))
            .collect();
        Emitted { text, top, ports }
    }

    // ------------------------------------------------------------ net lookup

    /// What net `n` is once a `Const`, `Concat` or `Slice` driving it is looked
    /// through: a constant bit, another net, or itself.
    fn resolve(&mut self, n: NetId) -> Bit {
        if let Some(b) = self.memo.get(&n) {
            return *b;
        }
        let m = self.m;
        let b = match self.drivers.get(&n).cloned() {
            Some(Source::Cell { cell, bit, .. }) => {
                let c = &m.cells[cell];
                match &c.kind {
                    CellKind::Const { value } => {
                        let w = c.pins["out"].width();
                        Bit::konst(const_bits(value, w)[bit as usize])
                    }
                    CellKind::Concat => {
                        let nets: Vec<NetId> = c
                            .pins
                            .iter()
                            .filter(|(p, _)| **p != "out")
                            .flat_map(|(_, b)| b.nets.iter().copied())
                            .collect();
                        self.resolve(nets[bit as usize])
                    }
                    CellKind::Slice { lo, .. } => {
                        let src = c.pins["a"].nets[(*lo + bit) as usize];
                        self.resolve(src)
                    }
                    _ => Bit::Net(n.0 + 2),
                }
            }
            Some(Source::Port { .. }) => Bit::Net(n.0 + 2),
            None => panic!("net {} has no driver (validate guarantees one)", n.0),
        };
        self.memo.insert(n, b);
        b
    }

    fn bits(&mut self, b: &Bits) -> Vec<Bit> {
        b.nets.iter().map(|n| self.resolve(*n)).collect()
    }

    /// `b` widened to `w` bits: sign-extended when `signed`, else
    /// zero-extended. Never narrows.
    fn widen(&mut self, b: &Bits, w: u32, signed: bool) -> Vec<Bit> {
        let mut v = self.bits(b);
        if (v.len() as u32) < w {
            let pad = if signed {
                match v.last() {
                    Some(last) => *last,
                    None => crate::ir::failure::limitation(
                        "cannot sign-extend a zero-width operand".into(),
                    ),
                }
            } else {
                Bit::Zero
            };
            v.resize(w as usize, pad);
        }
        v
    }

    /// The nets a cell drives, as plain bits (they are never aliases).
    fn out(b: &Bits) -> Vec<Bit> {
        b.nets.iter().map(|n| Bit::Net(n.0 + 2)).collect()
    }

    fn fresh(&mut self, n: u32) -> Vec<Bit> {
        let v = (0..n).map(|i| Bit::Net(self.next_net + i)).collect();
        self.next_net += n;
        v
    }

    // ------------------------------------------------------------- emission

    fn add_cell(&mut self, name: String, ty: &str, params: Vec<(&str, J)>, ports: Vec<Port>) {
        let dirs = ports
            .iter()
            .map(|(p, out, _)| (p.to_string(), J::s(if *out { "output" } else { "input" })))
            .collect();
        let conns = ports
            .iter()
            .map(|(p, _, b)| (p.to_string(), bits_j(b)))
            .collect();
        let params = params
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        // `$`-prefixed like Yosys's own generated cell names; Yosys keeps wires
        // and cells in one namespace, and a wire name never starts with `$`.
        self.cells.push((
            format!("${name}"),
            J::Obj(vec![
                ("hide_name".into(), J::Int(0)),
                ("type".into(), J::s(ty)),
                ("parameters".into(), J::Obj(params)),
                ("attributes".into(), J::Obj(vec![])),
                ("port_directions".into(), J::Obj(dirs)),
                ("connections".into(), J::Obj(conns)),
            ]),
        ));
    }

    /// A name for the vector a cell drives: its source name when every net
    /// carries the same one, else `c<idx>_<kind>`. Also recorded as a netname,
    /// with `init` for a register's `q`.
    fn name_output(&mut self, c: usize, cell: &Cell, pin: &str, bits: &Bits, init: Option<String>) {
        let base = base_name(self.m, c, cell, pin, bits);
        let sourced = self.m.nets[bits.nets[0].0 as usize].name.is_some()
            && base != format!("c{c}_{}", kind_word(cell));
        let name = legal_name(&base, &mut self.used);
        let mut attrs = Vec::new();
        if let Some(bits) = init {
            attrs.push(("init".to_string(), J::s(bits)));
        }
        self.netnames.push((
            name,
            J::Obj(vec![
                ("hide_name".into(), J::Int(i64::from(!sourced))),
                ("bits".into(), bits_j(&Self::out(bits))),
                ("attributes".into(), J::Obj(attrs)),
            ]),
        ));
    }

    fn cell(&mut self, c: usize, cell: &Cell) {
        let p = &cell.pins;
        let kind = kind_word(cell);
        let cname = |s: &mut Self| legal_name(&format!("c{c}_{kind}"), &mut s.used_cells);

        // Cells with no Yosys counterpart: their outputs are re-wired by `resolve`.
        if matches!(
            cell.kind,
            CellKind::Const { .. } | CellKind::Concat | CellKind::Slice { .. }
        ) {
            return;
        }
        if let CellKind::Mem { .. } = &cell.kind {
            return self.memory(c, cell);
        }
        if let CellKind::BlackBox { .. } = &cell.kind {
            return self.black_box(c, cell);
        }
        match &cell.kind {
            CellKind::Dff { clock, edge } => return self.register(c, cell, *clock, *edge, None),
            CellKind::Adff { clock, edge, value } => {
                return self.register(c, cell, *clock, *edge, Some(value));
            }
            _ => {}
        }

        let out = &p["out"];
        let w = out.width();
        // `ir::exec::arith`: signed when either operand pin is, for both.
        let arith_signed =
            p.get("a").is_some_and(|a| a.signed) || p.get("b").is_some_and(|b| b.signed);
        let binary = |s: &mut Self, ty: &str, a: Vec<Bit>, b: Vec<Bit>, sg: bool| {
            let params = vec![
                ("A_SIGNED", int_param(u32::from(sg))),
                ("A_WIDTH", int_param(a.len() as u32)),
                ("B_SIGNED", int_param(u32::from(sg))),
                ("B_WIDTH", int_param(b.len() as u32)),
                ("Y_WIDTH", int_param(w)),
            ];
            let name = cname(s);
            s.add_cell(
                name,
                ty,
                params,
                vec![
                    ("A", false, a),
                    ("B", false, b),
                    ("Y", true, Self::out(out)),
                ],
            );
        };
        let unary = |s: &mut Self, ty: &str, a: Vec<Bit>, sg: bool| {
            let params = vec![
                ("A_SIGNED", int_param(u32::from(sg))),
                ("A_WIDTH", int_param(a.len() as u32)),
                ("Y_WIDTH", int_param(w)),
            ];
            let name = cname(s);
            s.add_cell(
                name,
                ty,
                params,
                vec![("A", false, a), ("Y", true, Self::out(out))],
            );
        };
        // Verilog widens a bitwise op's operand to the target width; `ir::exec`
        // does not, so a wider `out` must not slip through.
        if matches!(
            cell.kind,
            CellKind::Not | CellKind::And | CellKind::Or | CellKind::Xor
        ) && w != p["a"].width()
        {
            crate::ir::failure::limitation(format!(
                "cell {c}: bitwise cell output is {} bits but its operand is {}",
                w,
                p["a"].width()
            ));
        }

        match &cell.kind {
            CellKind::Add
            | CellKind::AddWrap
            | CellKind::Sub
            | CellKind::SubWrap
            | CellKind::Mul
            | CellKind::MulWrap => {
                let ty = match cell.kind {
                    CellKind::Add | CellKind::AddWrap => "$add",
                    CellKind::Sub | CellKind::SubWrap => "$sub",
                    _ => "$mul",
                };
                let a = self.widen(&p["a"], w, arith_signed);
                let b = self.widen(&p["b"], w, arith_signed);
                // Both operands already span `Y_WIDTH`, so the sign flag is moot.
                binary(self, ty, a, b, false);
            }
            // `ir::exec` negates the operand as signed.
            CellKind::Neg => {
                let a = self.widen(&p["a"], w, true);
                unary(self, "$neg", a, true);
            }
            // A `signed` operand keeps its sign as the result grows.
            CellKind::Shl => {
                let a = self.widen(&p["a"], w, p["a"].signed);
                let b = self.bits(&p["b"]);
                binary(self, "$shl", a, b, false);
            }
            CellKind::Shr => {
                let (a, b) = (self.bits(&p["a"]), self.bits(&p["b"]));
                binary(self, "$shr", a, b, false);
            }
            CellKind::And | CellKind::Or | CellKind::Xor => {
                let ty = match cell.kind {
                    CellKind::And => "$and",
                    CellKind::Or => "$or",
                    _ => "$xor",
                };
                let (a, b) = (self.bits(&p["a"]), self.bits(&p["b"]));
                binary(self, ty, a, b, false);
            }
            CellKind::Not => {
                let a = self.bits(&p["a"]);
                unary(self, "$not", a, false);
            }
            CellKind::RedAnd | CellKind::RedOr | CellKind::RedXor => {
                let ty = match cell.kind {
                    CellKind::RedAnd => "$reduce_and",
                    CellKind::RedOr => "$reduce_or",
                    _ => "$reduce_xor",
                };
                let a = self.bits(&p["a"]);
                unary(self, ty, a, false);
            }
            CellKind::LogicNot => {
                let a = self.bits(&p["a"]);
                unary(self, "$logic_not", a, false);
            }
            CellKind::LogicAnd | CellKind::LogicOr => {
                let ty = if matches!(cell.kind, CellKind::LogicAnd) {
                    "$logic_and"
                } else {
                    "$logic_or"
                };
                let (a, b) = (self.bits(&p["a"]), self.bits(&p["b"]));
                binary(self, ty, a, b, false);
            }
            CellKind::Eq | CellKind::Ne => {
                let ty = if matches!(cell.kind, CellKind::Eq) {
                    "$eq"
                } else {
                    "$ne"
                };
                let (a, b) = (self.bits(&p["a"]), self.bits(&p["b"]));
                binary(self, ty, a, b, false);
            }
            CellKind::Lt { signed }
            | CellKind::Le { signed }
            | CellKind::Gt { signed }
            | CellKind::Ge { signed } => {
                let ty = match cell.kind {
                    CellKind::Lt { .. } => "$lt",
                    CellKind::Le { .. } => "$le",
                    CellKind::Gt { .. } => "$gt",
                    _ => "$ge",
                };
                let (a, b) = (self.bits(&p["a"]), self.bits(&p["b"]));
                binary(self, ty, a, b, *signed);
            }
            // Yosys `$mux` is `Y = S ? B : A`; the IR picks `a` when `sel` is 1.
            CellKind::Mux => {
                let (sel, a, b) = (self.bits(&p["sel"]), self.bits(&p["a"]), self.bits(&p["b"]));
                let name = cname(self);
                self.add_cell(
                    name,
                    "$mux",
                    vec![("WIDTH", int_param(w))],
                    vec![
                        ("A", false, b),
                        ("B", false, a),
                        ("S", false, sel),
                        ("Y", true, Self::out(out)),
                    ],
                );
            }
            CellKind::Dff { .. }
            | CellKind::Adff { .. }
            | CellKind::Const { .. }
            | CellKind::Concat
            | CellKind::Slice { .. }
            | CellKind::Mem { .. }
            | CellKind::BlackBox { .. } => unreachable!("handled above"),
        }
        self.name_output(c, cell, "out", out, None);
    }

    fn register(
        &mut self,
        c: usize,
        cell: &Cell,
        clock: NetId,
        edge: Edge,
        reset: Option<&ConstVal>,
    ) {
        let q = &cell.pins["q"];
        let w = q.width();
        let d = self.bits(&cell.pins["d"]);
        let clk = vec![self.resolve(clock)];
        let pol = int_bit(edge == Edge::Rise);
        let name = legal_name(&format!("c{c}_{}", kind_word(cell)), &mut self.used_cells);
        match reset {
            None => self.add_cell(
                name,
                "$dff",
                vec![("WIDTH", int_param(w)), ("CLK_POLARITY", pol)],
                vec![
                    ("CLK", false, clk),
                    ("D", false, d),
                    ("Q", true, Self::out(q)),
                ],
            ),
            Some(v) => {
                let arst = self.bits(&cell.pins["arst"]);
                self.add_cell(
                    name,
                    "$adff",
                    vec![
                        ("WIDTH", int_param(w)),
                        ("CLK_POLARITY", pol),
                        ("ARST_POLARITY", int_bit(true)),
                        ("ARST_VALUE", J::s(msb_first(&const_bits(v, w)))),
                    ],
                    vec![
                        ("ARST", false, arst),
                        ("CLK", false, clk),
                        ("D", false, d),
                        ("Q", true, Self::out(q)),
                    ],
                );
            }
        }
        // Yosys carries the power-on value as `init` on the `q` wire.
        let init = super::power_on_bits(self.m, q);
        self.name_output(c, cell, "q", q, Some(init));
    }

    /// `a < depth`, 1 bit: the guard a memory port needs when its address can
    /// name a word past the end.
    fn below_depth(&mut self, c: usize, tag: &str, addr: &[Bit], depth: u128) -> Bit {
        let rw = addr.len() as u32;
        let konst: Vec<Bit> = (0..rw)
            .map(|i| Bit::konst(i < 128 && (depth >> i) & 1 == 1))
            .collect();
        let y = self.fresh(1);
        let name = legal_name(&format!("c{c}_{tag}"), &mut self.used_cells);
        self.add_cell(
            name,
            "$lt",
            vec![
                ("A_SIGNED", int_param(0)),
                ("A_WIDTH", int_param(rw)),
                ("B_SIGNED", int_param(0)),
                ("B_WIDTH", int_param(rw)),
                ("Y_WIDTH", int_param(1)),
            ],
            vec![
                ("A", false, addr.to_vec()),
                ("B", false, konst),
                ("Y", true, y.clone()),
            ],
        );
        y[0]
    }

    fn memory(&mut self, c: usize, cell: &Cell) {
        let CellKind::Mem {
            depth,
            init,
            read_ports,
            edge,
        } = &cell.kind
        else {
            unreachable!("memory() is only called for a Mem cell")
        };
        if *depth > MAX_MEM_DEPTH {
            crate::ir::failure::limitation(format!(
                "memory of depth {depth} is deeper than the netlist backends emit ({MAX_MEM_DEPTH})"
            ));
        }
        // A memory nothing reads has no observable effect.
        if read_ports.is_empty() {
            return;
        }
        let depth = *depth;
        let w = read_ports[0].1.width();
        let abits = (128 - depth.saturating_sub(1).leading_zeros()).max(1);
        let every_address_exists = |rw: u32| rw < 128 && (1u128 << rw) <= depth;
        // A port address as exactly `abits` bits: truncated, or zero-extended.
        let to_abits = |mut a: Vec<Bit>| {
            a.resize(abits as usize, Bit::Zero);
            a
        };
        let init_word = const_bits(init, w);
        let rd_n = read_ports.len() as u32;
        let has_write = cell.pins.contains_key("clock");
        let wr_n = u32::from(has_write);

        let mut rd_addr = Vec::new();
        let mut rd_data = Vec::new();
        // Out-of-range reads return `init`: (guard bit, raw data, final out).
        let mut fixups: Vec<(Bit, Vec<Bit>, Vec<Bit>)> = Vec::new();
        for (raddr, rdata) in read_ports {
            let a = self.bits(raddr);
            let guard = (!every_address_exists(raddr.width()))
                .then(|| self.below_depth(c, "rd_inrange", &a, depth));
            rd_addr.extend(to_abits(a));
            match guard {
                None => rd_data.extend(Self::out(rdata)),
                Some(g) => {
                    let raw = self.fresh(w);
                    rd_data.extend(raw.clone());
                    fixups.push((g, raw, Self::out(rdata)));
                }
            }
        }

        let x = |n: u32| "x".repeat(n as usize);
        // A zero-width parameter is written as one `0`, as Yosys writes it.
        let z = |n: u32| "0".repeat(n.max(1) as usize);
        let mut word_init = Vec::new();
        for _ in 0..depth {
            word_init.extend(init_word.iter().copied());
        }
        let memid = legal_name(&format!("mem{c}"), &mut self.used_cells);
        let params = vec![
            ("MEMID", J::s(format!("\\{memid}"))),
            ("SIZE", int_param(depth as u32)),
            ("OFFSET", int_param(0)),
            ("ABITS", int_param(abits)),
            ("WIDTH", int_param(w)),
            ("INIT", J::s(msb_first(&word_init))),
            ("RD_PORTS", int_param(rd_n)),
            ("RD_CLK_ENABLE", J::s(z(rd_n))),
            ("RD_CLK_POLARITY", J::s(z(rd_n))),
            ("RD_TRANSPARENCY_MASK", J::s(z(rd_n * wr_n))),
            ("RD_COLLISION_X_MASK", J::s(z(rd_n * wr_n))),
            ("RD_WIDE_CONTINUATION", J::s(z(rd_n))),
            ("RD_CE_OVER_SRST", J::s(z(rd_n))),
            ("RD_ARST_VALUE", J::s(x(rd_n * w))),
            ("RD_SRST_VALUE", J::s(x(rd_n * w))),
            ("RD_INIT_VALUE", J::s(x(rd_n * w))),
            ("WR_PORTS", int_param(wr_n)),
            ("WR_CLK_ENABLE", J::s(if has_write { "1" } else { "0" })),
            (
                "WR_CLK_POLARITY",
                J::s(if has_write && *edge == Edge::Rise {
                    "1"
                } else {
                    "0"
                }),
            ),
            ("WR_PRIORITY_MASK", J::s(z(wr_n * wr_n))),
            ("WR_WIDE_CONTINUATION", J::s(z(wr_n))),
        ];
        let mut ports: Vec<Port> = vec![
            ("RD_ADDR", false, rd_addr),
            ("RD_ARST", false, vec![Bit::Zero; rd_n as usize]),
            ("RD_CLK", false, vec![Bit::X; rd_n as usize]),
            ("RD_DATA", true, rd_data),
            ("RD_EN", false, vec![Bit::One; rd_n as usize]),
            ("RD_SRST", false, vec![Bit::Zero; rd_n as usize]),
        ];
        if has_write {
            let wa = self.bits(&cell.pins["waddr"]);
            let wen = self.resolve_one(&cell.pins["wen"]);
            // A write past the end is dropped (`ir::exec`).
            let en = if every_address_exists(cell.pins["waddr"].width()) {
                wen
            } else {
                let g = self.below_depth(c, "wr_inrange", &wa, depth);
                self.and1(c, wen, g)
            };
            ports.extend([
                ("WR_ADDR", false, to_abits(wa)),
                (
                    "WR_CLK",
                    false,
                    vec![self.resolve(cell.pins["clock"].nets[0])],
                ),
                ("WR_DATA", false, self.bits(&cell.pins["wdata"])),
                ("WR_EN", false, vec![en; w as usize]),
            ]);
        } else {
            // A ROM: no write port, but the pins still exist (empty), as Yosys writes it.
            ports.extend([
                ("WR_ADDR", false, vec![]),
                ("WR_CLK", false, vec![]),
                ("WR_DATA", false, vec![]),
                ("WR_EN", false, vec![]),
            ]);
        }
        self.add_cell(memid.clone(), "$mem_v2", params, ports);

        for (guard, raw, fin) in fixups {
            let name = legal_name(&format!("c{c}_rd_guard"), &mut self.used_cells);
            // Out of range (`S` = 0) is the seed word; in range is the read.
            let seed: Vec<Bit> = init_word.iter().map(|b| Bit::konst(*b)).collect();
            self.add_cell(
                name,
                "$mux",
                vec![("WIDTH", int_param(w))],
                vec![
                    ("A", false, seed),
                    ("B", false, raw),
                    ("S", false, vec![guard]),
                    ("Y", true, fin),
                ],
            );
        }
    }

    fn resolve_one(&mut self, b: &Bits) -> Bit {
        self.resolve(b.nets[0])
    }

    /// `a & b`, 1 bit, as a fresh net.
    fn and1(&mut self, c: usize, a: Bit, b: Bit) -> Bit {
        let y = self.fresh(1);
        let name = legal_name(&format!("c{c}_wr_en"), &mut self.used_cells);
        self.add_cell(
            name,
            "$and",
            vec![
                ("A_SIGNED", int_param(0)),
                ("A_WIDTH", int_param(1)),
                ("B_SIGNED", int_param(0)),
                ("B_WIDTH", int_param(1)),
                ("Y_WIDTH", int_param(1)),
            ],
            vec![
                ("A", false, vec![a]),
                ("B", false, vec![b]),
                ("Y", true, y.clone()),
            ],
        );
        y[0]
    }

    fn black_box(&mut self, c: usize, cell: &Cell) {
        let CellKind::BlackBox { params, .. } = &cell.kind else {
            unreachable!("black_box() is only called for a BlackBox cell")
        };
        let sp = extern_spelling(self.m, cell, self.project);
        let outs: HashSet<String> = output_pins(self.m, cell)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        let mut ports: Vec<Port> = Vec::new();
        let mut names: Vec<(&'static str, String)> =
            sp.pins.iter().map(|(k, v)| (*k, v.clone())).collect();
        names.sort();
        let mut pin_names: Vec<&str> = Vec::new();
        for (pin, spelled) in &names {
            pin_names.push(spelled);
            let bits = &cell.pins[pin];
            if outs.contains(*pin) {
                ports.push((spelled, true, Self::out(bits)));
            } else {
                let b = self.bits(bits);
                ports.push((spelled, false, b));
            }
        }
        let pvals: Vec<(&str, J)> = params
            .iter()
            .zip(&sp.params)
            .map(|((_, v), n)| (n.as_str(), param_value(*v)))
            .collect();
        let name = legal_name(&format!("u{c}"), &mut self.used_cells);
        self.add_cell(name, &sp.verilog_name, pvals, ports);
    }
}

/// An extern parameter: a JSON integer when it fits Yosys's 32-bit signed
/// parameter, else its two's-complement bits.
fn param_value(v: i128) -> J {
    match i32::try_from(v) {
        Ok(i) => J::Int(i64::from(i)),
        Err(_) => J::s(format!("{:b}", v as u128)),
    }
}

fn int_bit(b: bool) -> J {
    J::s(if b { "1" } else { "0" })
}

/// The lower-case word for a cell kind (`add`, `dff`, ...), as the Verilog
/// backend's `c<idx>_<kind>` names use.
fn kind_word(cell: &Cell) -> String {
    format!("{:?}", cell.kind)
        .chars()
        .take_while(|ch| ch.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}
