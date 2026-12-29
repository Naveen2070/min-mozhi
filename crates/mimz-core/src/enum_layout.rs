//! The on-wire layout of an enum value: the tag above the payload of the widest
//! variant, each variant's fields packed from the top of that payload.
//!
//! A module's payload field may be sized by a parameter, so a width belongs to
//! one set of parameter values: ask with the values in use, and do not keep the
//! answer on the declaration (BUG-147).

use crate::ast::{EnumDecl, Expr, Type};
use crate::checker::consteval;

/// Bits of the tag.
pub(crate) fn tag_width(e: &EnumDecl) -> u32 {
    consteval::clog2_bits(e.variants.len() as u128).max(1)
}

/// Bits of one payload field, `value` folding its width expression. Zero for a
/// type the checker rejects as a field.
pub(crate) fn field_width(ty: &Type, value: &impl Fn(&Expr) -> Option<u32>) -> u32 {
    match ty {
        Type::Bit => 1,
        Type::Bits(e) | Type::Signed(e) => value(e).unwrap_or(0),
        Type::Named(_) | Type::Bundle { .. } | Type::Array { .. } => 0,
    }
}

/// Bits of the tag and the widest payload together.
pub(crate) fn total_width(e: &EnumDecl, value: &impl Fn(&Expr) -> Option<u32>) -> u32 {
    let payload = e
        .variants
        .iter()
        .map(|v| v.fields.iter().map(|f| field_width(&f.ty, value)).sum())
        .max()
        .unwrap_or(0);
    tag_width(e) + payload
}
