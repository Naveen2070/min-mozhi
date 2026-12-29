//! An enum's widths in the Verilog: numbers at the default parameters, and text
//! over the parameters where a payload field names one, because one Verilog
//! module serves every instance.

use super::*;
use crate::enum_layout;
use crate::span::Span;

impl<'a> Emitter<'a> {
    /// The enum `name` means inside the current module: its own before any
    /// other of that name.
    pub(super) fn enum_in_scope(&self, name: &str) -> Option<&'a EnumDecl> {
        self.cur_module_enums
            .get(name)
            .copied()
            .or_else(|| self.project.first_enum(name))
    }

    fn value_at_defaults(&self, e: &Expr) -> Option<u32> {
        crate::emit_verilog::kinds::at_defaults(e, &self.env).map(|v| v.to_i128_saturating() as u32)
    }

    /// The width of `e`'s values at the default parameters.
    pub(super) fn enum_total(&self, e: &EnumDecl) -> u32 {
        enum_layout::total_width(e, &|w| self.value_at_defaults(w))
    }

    pub(super) fn field_total(&self, ty: &Type) -> u32 {
        enum_layout::field_width(ty, &|w| self.value_at_defaults(w))
    }

    /// Whether a payload field of `e` is sized by a parameter.
    pub(super) fn enum_is_parametric(&self, e: &EnumDecl) -> bool {
        e.variants.iter().flat_map(|v| &v.fields).any(|f| {
            matches!(&f.ty, Type::Bits(w) | Type::Signed(w)
                if consteval::eval(w, &self.env).is_err())
        })
    }

    /// The payload width of the widest variant, as Verilog over the parameters.
    pub(super) fn enum_payload_text(&mut self, e: &EnumDecl) -> String {
        let mut sums: Vec<String> = Vec::new();
        for v in e.variants.iter().filter(|v| !v.fields.is_empty()) {
            let sum = fields_width(v.fields.iter().map(|f| &f.ty), v.name.span);
            let sum = self.expr(&sum);
            // Two variants of the same shape need no comparison.
            if !sums.contains(&sum) {
                sums.push(sum);
            }
        }
        sums.into_iter()
            .reduce(|a, b| format!("((({a}) > ({b})) ? ({a}) : ({b}))"))
            .unwrap_or_else(|| "0".to_string())
    }

    /// The width of `e`'s values as Verilog text, usable in the module header.
    pub(super) fn enum_total_text(&mut self, e: &EnumDecl) -> String {
        format!(
            "({}) + {}",
            self.enum_payload_text(e),
            enum_layout::tag_width(e)
        )
    }

    /// Makes each parameter-sized enum's payload width a parameter of the
    /// sizing environment, under the `localparam` that will declare it.
    pub(super) fn note_enum_payloads(&mut self) {
        let mut sized: Vec<(String, u32)> = self
            .cur_module_enums
            .values()
            .filter(|e| self.enum_is_parametric(e))
            .map(|e| {
                let payload = self.enum_total(e) - enum_layout::tag_width(e);
                (payload_name(&e.name.name), payload)
            })
            .collect();
        sized.sort();
        for (name, value) in sized {
            self.env.insert(
                crate::emit_verilog::kinds::param_key(&name),
                consteval::ConstVal::from_i128(i128::from(value)),
            );
        }
    }

    /// The `localparam` encoding lines for one enum.
    pub(super) fn enum_localparams(&mut self, e: &EnumDecl) -> String {
        let tag_w = enum_layout::tag_width(e);
        let total_w = self.enum_total(e);
        let mut out = String::new();
        let symbolic = self.enum_is_parametric(e).then(|| {
            let payload = payload_name(&e.name.name);
            let text = self.enum_payload_text(e);
            out.push_str(&format!("    localparam {payload} = {text};\n"));
            (format!("{payload} + {tag_w}"), payload)
        });
        for (i, v) in e.variants.iter().enumerate() {
            let (hi, value) = match &symbolic {
                Some((total, payload)) => (
                    format!("({total})-1"),
                    format!("{{{tag_w}'d{i}, {{{payload}{{1'b0}}}}}}"),
                ),
                // Tag-only: a plain decimal index, no width prefix.
                None if total_w == tag_w => ((total_w - 1).to_string(), format!("{i}")),
                // Tagged: the tag in the top bits, the payload zero.
                None => {
                    let mut limbs = vec![0u64; (total_w as usize).div_ceil(64)];
                    for bit in 0..tag_w {
                        if (i >> bit) & 1 == 1 {
                            let at = (total_w - tag_w + bit) as usize;
                            limbs[at / 64] |= 1 << (at % 64);
                        }
                    }
                    let hex: String = limbs.iter().rev().map(|l| format!("{l:016x}")).collect();
                    let hex = hex.trim_start_matches('0');
                    let hex = if hex.is_empty() { "0" } else { hex };
                    ((total_w - 1).to_string(), format!("{total_w}'h{hex}"))
                }
            };
            let name = self.enum_const(&e.name.name, &v.name.name);
            out.push_str(&format!("    localparam [{hi}:0] {name} = {value};\n"));
        }
        out
    }
}

/// The `localparam` holding a parameter-sized enum's payload width.
pub(super) fn payload_name(enum_name: &str) -> String {
    format!("__mimz_payload_{enum_name}")
}

pub(super) fn payload_ident(enum_name: &str, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Ident(payload_name(enum_name)),
        span,
    }
}

pub(super) fn int(value: u32, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Int {
            value: u128::from(value).into(),
            raw: value.to_string(),
        },
        span,
    }
}

pub(super) fn binary(op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
    let span = lhs.span;
    Expr {
        kind: ExprKind::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        },
        span,
    }
}

/// The sum of the widths of `types`, unfolded.
pub(super) fn fields_width<'t>(types: impl Iterator<Item = &'t Type>, span: Span) -> Expr {
    types
        .filter_map(|ty| match ty {
            Type::Bit => Some(int(1, span)),
            Type::Bits(e) | Type::Signed(e) => Some((**e).clone()),
            Type::Named(_) | Type::Bundle { .. } | Type::Array { .. } => None,
        })
        .reduce(|a, b| binary(BinOp::Add, a, b))
        .unwrap_or_else(|| int(0, span))
}
