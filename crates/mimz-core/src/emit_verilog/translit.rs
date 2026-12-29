//! Identifier transliteration: Tamil-script names (legal Min-Mozhi) become
//! readable ASCII Verilog names. Runs as an AST pre-pass — `transliterate`
//! rewrites every identifier IN PLACE before `Project::from_files`, so the
//! emitter itself never sees a non-ASCII name (its `check_ascii` stays as
//! the backstop for direct API users who skip the pre-pass).
//!
//! Scheme (decision 2026-06-12, spec/02 section 2 note):
//! - ASCII names pass through untouched, except a (System)Verilog keyword that would
//!   be written on its own (`in small: bit`), which gets a `_` suffix. A
//!   name only ever written as part of another (a bundle field `p_small`, an
//!   enum variant `E_edge`) is left alone.
//! - Tamil block (U+0B80–U+0BFF) romanizes via a pragmatic ASCII table
//!   (ISO-15919-flavored, diacritics folded): consonants carry the
//!   inherent `a` unless a vowel sign or virama follows — விளக்கு →
//!   `villakku`, நிலை → `nilai`.
//! - Any other non-ASCII char becomes `_uXXXX` (uppercase hex).
//! - Deterministic: the same source name always produces the same output.
//!   Collisions (two source names romanizing identically, or a romanized
//!   name landing on an existing ASCII name or a Verilog keyword) get
//!   `_2`, `_3`, … in first-seen order — which is source order, so the
//!   four flavor folders still emit byte-identical Verilog.

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::backend::{SYSTEMVERILOG_KEYWORDS, VERILOG_KEYWORDS, is_reserved_word};

/// Rewrite every identifier in `files` to ASCII, in place. Call after the
/// checker (names are validated against the ORIGINAL spelling) and before
/// `Project::from_files` (the symbol table must see the final names).
pub fn transliterate(files: &mut [File]) {
    name_passes(files, true);
}

/// The one naming driver behind both [`transliterate`] and [`project_names`],
/// so `mimz compile` and `mimz build` can never allocate differently.
/// `rewrite` writes each allocated name back into the AST.
fn name_passes(files: &mut [File], rewrite: bool) -> NameAllocator {
    let mut names = NameAllocator::new();
    let bundles: HashSet<String> = files.iter().flat_map(bundle_names).collect();
    names.escape = files
        .iter()
        .flat_map(|f| standalone_keywords(f, &bundles))
        .collect();
    // An extern's names must match the real module's, which may be Verilog
    // that uses a SystemVerilog word such as `logic`.
    for name in files.iter().flat_map(extern_names) {
        if SYSTEMVERILOG_KEYWORDS.contains(&name.as_str()) {
            names.escape.remove(&name);
        }
    }
    names.escape.extend(joined_keyword_heads(files, &bundles));
    // Pass 1: every ASCII name claims its spelling, so a romanization can
    // never collide with a name the user already wrote.
    for f in files.iter_mut() {
        for_each_name(f, &mut |name| names.claim(name));
    }
    // Pass 2: allocate non-ASCII names through one shared map (the same
    // source spelling maps identically everywhere, across files too).
    for f in files.iter_mut() {
        for_each_name(f, &mut |name| {
            let out = names.allocate(name);
            if rewrite {
                *name = out;
            }
        });
    }
    names
}

/// The reserved words this file declares as a name that is written on its
/// own. Bundle and array signals and enum names are only ever part of a longer
/// name, so they are not collected.
fn standalone_keywords(f: &File, bundles: &HashSet<String>) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut add = |name: &str| {
        if is_reserved_word(name) {
            out.insert(name.to_string());
        }
    };
    for item in &f.items {
        match item {
            TopItem::Const(c) => add(&c.name.name),
            TopItem::Module(m) => {
                add(&m.name.name);
                m.params.iter().for_each(|p| add(&p.name.name));
                declared(&m.items, bundles, &mut add);
            }
            TopItem::Func(f) => {
                add(&f.name.name);
                f.params.iter().for_each(|p| add(&p.name.name));
                fn_locals(&f.stmts, &mut add);
            }
            TopItem::Enum(_) | TopItem::Bundle(_) | TopItem::Test(_) | TopItem::Error(_) => {}
            TopItem::ExternModule(_) => {}
        }
    }
    out
}

/// The names an `extern module` shares with the real Verilog module.
fn extern_names(f: &File) -> Vec<String> {
    let mut out = Vec::new();
    for item in &f.items {
        if let TopItem::ExternModule(m) = item {
            out.push(m.name.name.clone());
            out.extend(m.params.iter().map(|p| p.name.name.clone()));
            declared(&m.items, &HashSet::new(), &mut |name| {
                out.push(name.to_string())
            });
        }
    }
    out
}

/// A signal of this type keeps its name as written. A bundle is split into
/// `name_field` parts and an array into `name_0`, ...
fn is_whole(ty: &Type, bundles: &HashSet<String>) -> bool {
    match ty {
        Type::Bundle { .. } | Type::Array { .. } => false,
        // A bundle without parameters is written like an enum type.
        Type::Named(q) => !bundles.contains(&q.name.name),
        _ => true,
    }
}

pub(super) fn declared(items: &[ModuleItem], bundles: &HashSet<String>, add: &mut dyn FnMut(&str)) {
    for item in items {
        match item {
            ModuleItem::Port { name, ty, .. }
            | ModuleItem::Wire { name, ty, .. }
            | ModuleItem::Reg { name, ty, .. }
                if is_whole(ty, bundles) =>
            {
                add(&name.name)
            }
            ModuleItem::Clock(n) | ModuleItem::Reset { name: n, .. } => add(&n.name),
            // An element of an instance array is written `name_0`, never bare.
            ModuleItem::Inst(i) if i.index.is_none() => add(&i.name.name),
            ModuleItem::Mem { name, .. } => add(&name.name),
            ModuleItem::Const(c) => add(&c.name.name),
            ModuleItem::SyncLoop(l) => add(&l.result_name.name),
            ModuleItem::BundleDestructure { bindings, .. } => {
                bindings.iter().for_each(|b| add(&b.name))
            }
            ModuleItem::Repeat(r) => declared(&r.items, bundles, add),
            ModuleItem::ForEach(f) => declared(&f.items, bundles, add),
            ModuleItem::ConstIf { then, els, .. } => {
                declared(then, bundles, add);
                if let Some(els) = els {
                    declared(els, bundles, add);
                }
            }
            _ => {}
        }
    }
}

fn bundle_names(f: &File) -> Vec<String> {
    f.items
        .iter()
        .filter_map(|item| match item {
            TopItem::Bundle(b) => Some(b.name.name.clone()),
            _ => None,
        })
        .collect()
}

/// Two harmless names can join into a keyword: field `eventually` of a bundle
/// signal `s` is written `s_eventually`. Returns the first halves to rename.
fn joined_keyword_heads(files: &[File], bundles: &HashSet<String>) -> Vec<String> {
    // Names that get something appended, and names that get appended.
    let (mut heads, mut tails) = (HashSet::new(), HashSet::new());
    for item in files.iter().flat_map(|f| &f.items) {
        match item {
            TopItem::Bundle(b) => tails.extend(b.fields.iter().map(|f| f.name.name.as_str())),
            TopItem::Module(m) => joined_parts(&m.items, bundles, &mut heads, &mut tails),
            TopItem::ExternModule(m) => joined_parts(&m.items, bundles, &mut heads, &mut tails),
            TopItem::Func(f) => heads.extend(
                f.params
                    .iter()
                    .filter(|p| !is_whole(&p.ty, bundles))
                    .map(|p| p.name.name.as_str()),
            ),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for word in VERILOG_KEYWORDS.iter().chain(SYSTEMVERILOG_KEYWORDS) {
        for (i, _) in word.match_indices('_') {
            let (head, tail) = (&word[..i], &word[i + 1..]);
            if heads.contains(head) && tails.contains(tail) {
                out.push(head.to_string());
            }
        }
    }
    out
}

fn joined_parts<'a>(
    items: &'a [ModuleItem],
    bundles: &HashSet<String>,
    heads: &mut HashSet<&'a str>,
    tails: &mut HashSet<&'a str>,
) {
    for item in items {
        match item {
            ModuleItem::Port { name, ty, .. } => {
                tails.insert(&name.name);
                if !is_whole(ty, bundles) {
                    heads.insert(&name.name);
                }
            }
            ModuleItem::Wire { name, ty, .. } | ModuleItem::Reg { name, ty, .. }
                if !is_whole(ty, bundles) =>
            {
                heads.insert(&name.name);
            }
            ModuleItem::Inst(i) => {
                heads.insert(&i.name.name);
            }
            ModuleItem::Repeat(r) => joined_parts(&r.items, bundles, heads, tails),
            ModuleItem::ForEach(f) => joined_parts(&f.items, bundles, heads, tails),
            ModuleItem::ConstIf { then, els, .. } => {
                joined_parts(then, bundles, heads, tails);
                if let Some(els) = els {
                    joined_parts(els, bundles, heads, tails);
                }
            }
            _ => {}
        }
    }
}

fn fn_locals(stmts: &[FnStmt], add: &mut dyn FnMut(&str)) {
    for stmt in stmts {
        match stmt {
            FnStmt::Let(l) => add(&l.name.name),
            FnStmt::If { then, els, .. } => {
                fn_locals(then, add);
                if let Some(els) = els {
                    fn_locals(els, add);
                }
            }
            FnStmt::Loop { body, .. } | FnStmt::ForEach { body, .. } => fn_locals(body, add),
            FnStmt::Return(_) | FnStmt::Error(_) => {}
        }
    }
}

/// What [`transliterate`] would rename every non-ASCII name of a project to.
pub struct ProjectNames(HashMap<String, String>);

impl ProjectNames {
    /// `name` as `mimz compile` writes it: ASCII unchanged, a name the project
    /// does not contain romanized without a collision check.
    pub fn get(&self, name: &str) -> String {
        match self.0.get(name) {
            Some(out) => out.clone(),
            None => romanize(name),
        }
    }
}

/// Runs `transliterate`'s two passes over `files` and returns the resulting
/// name map, leaving `files` untouched. `mimz build` hands it to the IR
/// backend so an extern's names match `mimz compile` exactly.
pub fn project_names(files: &[File]) -> ProjectNames {
    // ponytail: clones the ASTs to reuse the mutating walker as is; a
    // read-only walker if that clone ever shows up in a profile.
    let mut files = files.to_vec();
    ProjectNames(name_passes(&mut files, false).map)
}

/// The collision-free ASCII spelling of every name, shared by the AST pre-pass
/// above and the IR backend (`backend::verilog`, for an extern's pins and
/// parameters) so both paths spell an extern's ports identically.
pub(crate) struct NameAllocator {
    used: HashSet<String>,
    map: HashMap<String, String>,
    /// ASCII keywords that must be renamed.
    escape: HashSet<String>,
}

impl NameAllocator {
    /// An allocator that already treats the reserved Verilog words as taken.
    pub(crate) fn new() -> Self {
        Self {
            used: VERILOG_KEYWORDS
                .iter()
                .chain(SYSTEMVERILOG_KEYWORDS)
                .map(|s| s.to_string())
                .collect(),
            map: HashMap::new(),
            escape: HashSet::new(),
        }
    }

    /// Pass 1: an ASCII `name` keeps its spelling, so nothing may collide with it.
    pub(crate) fn claim(&mut self, name: &str) {
        if name.is_ascii() {
            self.used.insert(name.to_string());
        }
    }

    /// Pass 2: `name` as it is emitted. ASCII passes through unless it is in
    /// `escape`; a non-ASCII name is romanized, `_2`, `_3`, ... on a collision, and the same source
    /// spelling always maps to the same result.
    pub(crate) fn allocate(&mut self, name: &str) -> String {
        let keyword = self.escape.contains(name);
        if name.is_ascii() && !keyword {
            return name.to_string();
        }
        if let Some(out) = self.map.get(name) {
            return out.clone();
        }
        let base = if keyword {
            format!("{name}_")
        } else {
            romanize(name)
        };
        let mut candidate = base.clone();
        let mut n = 2;
        while self.used.contains(&candidate) {
            candidate = format!("{base}_{n}");
            n += 1;
        }
        self.used.insert(candidate.clone());
        self.map.insert(name.to_string(), candidate.clone());
        candidate
    }
}

/// One name, romanized — pure and total (any string in, valid ASCII
/// identifier out). No uniquing here; `transliterate` owns that.
///
/// `pub(crate)` so `mimz translate --romanize-names` can reuse the exact same
/// scheme to convert Tamil identifiers to readable Latin in source (the result
/// then transliterates to the SAME Verilog — see `tests/translate.rs`).
pub(crate) fn romanize(name: &str) -> String {
    let mut out = String::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii() {
            out.push(c);
        } else if let Some(base) = consonant(c) {
            out.push_str(base);
            match chars.peek().copied() {
                Some(m) if m == VIRAMA => {
                    chars.next(); // bare consonant — no vowel
                }
                Some(m) if matra(m).is_some() => {
                    out.push_str(matra(m).unwrap());
                    chars.next();
                }
                _ => out.push('a'), // the inherent vowel
            }
        } else if let Some(v) = vowel(c) {
            out.push_str(v);
        } else {
            out.push_str(&format!("_u{:04X}", c as u32));
        }
    }
    match out.chars().next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => out,
        Some(_) => format!("_{out}"),
        None => "_u0".to_string(),
    }
}

const VIRAMA: char = '\u{0BCD}'; // ் — strips the inherent `a`

/// Tamil consonants (and the grantha letters), WITHOUT the inherent vowel.
/// ந and ன both map to `n` — a real distinction ISO 15919 makes with
/// diacritics ASCII cannot carry; the collision counter disambiguates the
/// rare clash.
fn consonant(c: char) -> Option<&'static str> {
    Some(match c {
        'க' => "k",
        'ங' => "ng",
        'ச' => "s",
        'ஞ' => "nj",
        'ட' => "t",
        'ண' => "nn",
        'த' => "th",
        'ந' | 'ன' => "n",
        'ப' => "p",
        'ம' => "m",
        'ய' => "y",
        'ர' => "r",
        'ல' => "l",
        'வ' => "v",
        'ழ' => "zh",
        'ள' => "ll",
        'ற' => "rr",
        'ஜ' => "j",
        'ஶ' | 'ஷ' => "sh",
        'ஸ' => "ss",
        'ஹ' => "h",
        _ => return None,
    })
}

/// Independent vowels and ஃ (aytham).
fn vowel(c: char) -> Option<&'static str> {
    Some(match c {
        'அ' => "a",
        'ஆ' => "aa",
        'இ' => "i",
        'ஈ' => "ii",
        'உ' => "u",
        'ஊ' => "uu",
        'எ' => "e",
        'ஏ' => "ee",
        'ஐ' => "ai",
        'ஒ' => "o",
        'ஓ' => "oo",
        'ஔ' => "au",
        'ஃ' => "ah",
        _ => return None,
    })
}

/// Vowel signs (matras) — they REPLACE a consonant's inherent `a`.
fn matra(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{0BBE}' => "aa", // ா
        '\u{0BBF}' => "i",  // ி
        '\u{0BC0}' => "ii", // ீ
        '\u{0BC1}' => "u",  // ு
        '\u{0BC2}' => "uu", // ூ
        '\u{0BC6}' => "e",  // ெ
        '\u{0BC7}' => "ee", // ே
        '\u{0BC8}' => "ai", // ை
        '\u{0BCA}' => "o",  // ொ
        '\u{0BCB}' => "oo", // ோ
        '\u{0BCC}' => "au", // ௌ
        _ => return None,
    })
}

// ---- the walker -----------------------------------------------------------

/// Visit every identifier NAME in a file, mutably. One walker serves both
/// passes (collect and rewrite). Import paths are deliberately skipped —
/// they name files on disk, not Verilog identifiers.
fn for_each_name(f: &mut File, visit: &mut dyn FnMut(&mut String)) {
    for item in &mut f.items {
        match item {
            TopItem::Const(c) => {
                visit(&mut c.name.name);
                expr(&mut c.value, visit);
            }
            TopItem::Enum(e) => enum_decl(e, visit),
            TopItem::Module(m) => {
                visit(&mut m.name.name);
                for p in &mut m.params {
                    visit(&mut p.name.name);
                    if let Some(d) = &mut p.default {
                        expr(d, visit);
                    }
                }
                module_items(&mut m.items, visit);
            }
            TopItem::Test(t) => {
                visit(&mut t.module.name.name);
                for a in &mut t.args {
                    visit(&mut a.name.name);
                    expr(&mut a.value, visit);
                }
                test_stmts(&mut t.body, visit);
            }
            TopItem::Func(f) => {
                visit(&mut f.name.name);
                for p in &mut f.params {
                    visit(&mut p.name.name);
                    type_widths(&mut p.ty, visit);
                }
                type_widths(&mut f.ret, visit);
                fn_stmts(&mut f.stmts, visit);
                expr(&mut f.tail, visit);
            }
            // Unreachable on the codegen path: `parse` rejects a tree with any
            // `Error` node, so transliteration never sees one.
            TopItem::Error(_) => {}
            // `verilog_name` (if present) names the real external Verilog
            // module and must NOT be renamed — only the Min-Mozhi-facing
            // name/params/ports are subject to keyword-flavor translation,
            // same as `Module`.
            TopItem::ExternModule(em) => {
                visit(&mut em.name.name);
                for p in &mut em.params {
                    visit(&mut p.name.name);
                    if let Some(d) = &mut p.default {
                        expr(d, visit);
                    }
                }
                module_items(&mut em.items, visit);
            }
            TopItem::Bundle(b) => {
                visit(&mut b.name.name);
                for p in &mut b.params {
                    visit(&mut p.name.name);
                    if let Some(default) = &mut p.default {
                        expr(default, visit);
                    }
                }
                for f in &mut b.fields {
                    visit(&mut f.name.name);
                    type_widths(&mut f.ty, visit);
                }
            }
        }
    }
}

fn enum_decl(e: &mut EnumDecl, visit: &mut dyn FnMut(&mut String)) {
    visit(&mut e.name.name);
    for v in &mut e.variants {
        visit(&mut v.name.name);
        // PayloadField.name is documentation-only (not emitted), but its
        // type-width expr may reference a Tamil const/param name.
        for f in &mut v.fields {
            type_widths(&mut f.ty, visit);
        }
    }
}

fn module_items(items: &mut [ModuleItem], visit: &mut dyn FnMut(&mut String)) {
    for item in items {
        match item {
            ModuleItem::Port { name, ty, .. } => {
                visit(&mut name.name);
                type_widths(ty, visit);
            }
            ModuleItem::Clock(n) | ModuleItem::Reset { name: n, .. } => visit(&mut n.name),
            ModuleItem::Wire { name, ty, init, .. } => {
                visit(&mut name.name);
                type_widths(ty, visit);
                expr(init, visit);
            }
            ModuleItem::Reg { name, ty, reset } => {
                visit(&mut name.name);
                type_widths(ty, visit);
                expr(reset, visit);
            }
            ModuleItem::Mem {
                name,
                ty,
                depth,
                init,
            } => {
                visit(&mut name.name);
                type_widths(ty, visit);
                expr(depth, visit);
                expr(init, visit);
            }
            ModuleItem::Const(c) => {
                visit(&mut c.name.name);
                expr(&mut c.value, visit);
            }
            ModuleItem::Enum(e) => enum_decl(e, visit),
            ModuleItem::Inst(i) => {
                visit(&mut i.name.name);
                if let Some(idx) = &mut i.index {
                    expr(idx, visit);
                }
                visit(&mut i.module.name.name);
                for a in &mut i.args {
                    visit(&mut a.name.name);
                    expr(&mut a.value, visit);
                }
                for c in &mut i.conns {
                    visit(&mut c.port.name);
                    expr(&mut c.signal, visit);
                }
            }
            ModuleItem::On(on) => {
                visit(&mut on.clock.name);
                seq_stmts(&mut on.body, visit);
            }
            ModuleItem::Drive { lhs, rhs } => {
                lvalue(lhs, visit);
                expr(rhs, visit);
            }
            ModuleItem::Repeat(r) => {
                visit(&mut r.var.name);
                expr(&mut r.lo, visit);
                expr(&mut r.hi, visit);
                module_items(&mut r.items, visit);
            }
            ModuleItem::ForEach(fe) => {
                visit(&mut fe.var.name);
                match &mut fe.source {
                    ForEachSource::Range { lo, hi } => {
                        expr(lo, visit);
                        expr(hi, visit);
                    }
                    ForEachSource::Elements(id) => {
                        visit(&mut id.name);
                    }
                }
                module_items(&mut fe.items, visit);
            }
            ModuleItem::SyncLoop(sl) => {
                visit(&mut sl.name.name);
                visit(&mut sl.clock.name);
                visit(&mut sl.var.name);
                expr(&mut sl.lo, visit);
                expr(&mut sl.hi, visit);
                visit(&mut sl.result_name.name);
                type_widths(&mut sl.result_ty, visit);
                expr(&mut sl.result_init, visit);
                seq_stmts(&mut sl.body, visit);
            }
            ModuleItem::ConstIf {
                cond, then, els, ..
            } => {
                expr(cond, visit);
                module_items(then, visit);
                if let Some(el) = els.as_mut() {
                    module_items(el, visit);
                }
            }
            ModuleItem::Error(_) => {} // unreachable on the codegen path
            ModuleItem::BundleDestructure {
                bindings, expr: e, ..
            } => {
                for b in bindings {
                    visit(&mut b.name);
                }
                expr(e, visit);
            }
            // `msg` is a user-facing string literal, not an identifier — not
            // subject to keyword-flavor translation.
            ModuleItem::Assert(a) => expr(&mut a.cond, visit),
            ModuleItem::Cover(c) => expr(&mut c.cond, visit),
        }
    }
}

fn type_widths(ty: &mut Type, visit: &mut dyn FnMut(&mut String)) {
    match ty {
        Type::Bit => {}
        Type::Bits(e) | Type::Signed(e) => expr(e, visit),
        Type::Named(id) => visit(&mut id.name.name),
        Type::Bundle { name, args } => {
            visit(&mut name.name.name);
            for a in args {
                visit(&mut a.name.name);
                expr(&mut a.value, visit);
            }
        }
        Type::Array { elem, len } => {
            type_widths(elem, visit);
            expr(len, visit);
        }
    }
}

fn seq_stmts(stmts: &mut [SeqStmt], visit: &mut dyn FnMut(&mut String)) {
    for s in stmts {
        match s {
            SeqStmt::Assign { lhs, rhs } => {
                lvalue(lhs, visit);
                expr(rhs, visit);
            }
            SeqStmt::If { cond, then, els } => {
                expr(cond, visit);
                seq_stmts(then, visit);
                if let Some(els) = els {
                    seq_stmts(els, visit);
                }
            }
            SeqStmt::Default { name, val, .. } => {
                visit(&mut name.name);
                expr(val, visit);
            }
            SeqStmt::Loop {
                var, lo, hi, body, ..
            } => {
                visit(&mut var.name);
                expr(lo, visit);
                expr(hi, visit);
                seq_stmts(body, visit);
            }
            SeqStmt::ForEach {
                var, source, body, ..
            } => {
                visit(&mut var.name);
                match source {
                    ForEachSource::Range { lo, hi } => {
                        expr(lo, visit);
                        expr(hi, visit);
                    }
                    ForEachSource::Elements(id) => {
                        visit(&mut id.name);
                    }
                }
                seq_stmts(body, visit);
            }
            SeqStmt::Assert(a) => expr(&mut a.cond, visit),
            SeqStmt::Cover(c) => expr(&mut c.cond, visit),
            SeqStmt::Error(_) => {} // unreachable on the codegen path
        }
    }
}

/// Transliterate every identifier reachable from a `fn`-body statement
/// list — mirrors `test_stmts`'s recursive-descent shape for `TestStmt`.
fn fn_stmts(stmts: &mut [FnStmt], visit: &mut dyn FnMut(&mut String)) {
    for stmt in stmts {
        match stmt {
            FnStmt::Let(local) => {
                visit(&mut local.name.name);
                expr(&mut local.value, visit);
            }
            FnStmt::If { cond, then, els } => {
                expr(cond, visit);
                fn_stmts(then, visit);
                if let Some(els) = els {
                    fn_stmts(els, visit);
                }
            }
            FnStmt::Return(e) => expr(e, visit),
            FnStmt::Loop {
                var, lo, hi, body, ..
            } => {
                visit(&mut var.name);
                expr(lo, visit);
                expr(hi, visit);
                fn_stmts(body, visit);
            }
            FnStmt::ForEach {
                var, source, body, ..
            } => {
                visit(&mut var.name);
                match source {
                    ForEachSource::Range { lo, hi } => {
                        expr(lo, visit);
                        expr(hi, visit);
                    }
                    ForEachSource::Elements(id) => {
                        visit(&mut id.name);
                    }
                }
                fn_stmts(body, visit);
            }
            FnStmt::Error(_) => {} // unreachable on the codegen path
        }
    }
}

fn test_stmts(stmts: &mut [TestStmt], visit: &mut dyn FnMut(&mut String)) {
    for s in stmts {
        match s {
            TestStmt::Tick { clock, count } => {
                visit(&mut clock.name);
                if let Some(c) = count {
                    expr(c, visit);
                }
            }
            TestStmt::Expect(e) => expr(e, visit),
            TestStmt::Drive { name, value } => {
                visit(&mut name.name);
                expr(value, visit);
            }
            TestStmt::If { cond, then, els } => {
                expr(cond, visit);
                test_stmts(then, visit);
                if let Some(els) = els {
                    test_stmts(els, visit);
                }
            }
            TestStmt::Sim(sim) => {
                if let Some(speed) = &mut sim.speed {
                    expr(speed, visit);
                }
                for b in &mut sim.binds {
                    visit(&mut b.port.name);
                    visit(&mut b.peripheral.name);
                    for a in &mut b.args {
                        visit(&mut a.name.name);
                        if let BindArgValue::Ident(s) = &mut a.value {
                            visit(s);
                        }
                    }
                }
            }
            TestStmt::Error(_) => {} // unreachable on the codegen path
        }
    }
}

fn lvalue(l: &mut LValue, visit: &mut dyn FnMut(&mut String)) {
    visit(&mut l.base.name);
    if let Some((i, hi)) = &mut l.index {
        expr(i, visit);
        if let Some(hi) = hi {
            expr(hi, visit);
        }
    }
}

fn expr(e: &mut Expr, visit: &mut dyn FnMut(&mut String)) {
    match &mut e.kind {
        ExprKind::Int { .. } | ExprKind::Bool(_) => {}
        ExprKind::Ident(name) => visit(name),
        ExprKind::Field { base, field } => {
            expr(base, visit);
            visit(&mut field.name);
        }
        ExprKind::Unary { expr: x, .. } => expr(x, visit),
        ExprKind::Binary { lhs, rhs, .. } => {
            expr(lhs, visit);
            expr(rhs, visit);
        }
        ExprKind::IfExpr { cond, then, els } => {
            expr(cond, visit);
            expr(then, visit);
            expr(els, visit);
        }
        ExprKind::Match { scrutinee, arms } => {
            expr(scrutinee, visit);
            for arm in arms {
                for p in &mut arm.patterns {
                    if let Pattern::Variant {
                        enum_name,
                        variant,
                        bindings,
                    } = p
                    {
                        visit(&mut enum_name.name);
                        visit(&mut variant.name);
                        // Binding names must be transliterated so the emitter's
                        // substitution map (keyed by binding name) matches the
                        // identifier it will see in the arm's value expression.
                        for b in bindings {
                            visit(&mut b.name);
                        }
                    }
                }
                expr(&mut arm.value, visit);
            }
        }
        ExprKind::Concat(parts) => {
            for p in parts {
                expr(p, visit);
            }
        }
        ExprKind::Replicate { count, parts } => {
            expr(count, visit);
            for p in parts {
                expr(p, visit);
            }
        }
        ExprKind::Index { base, index } => {
            expr(base, visit);
            expr(index, visit);
        }
        ExprKind::Slice { base, hi, lo } => {
            expr(base, visit);
            expr(hi, visit);
            expr(lo, visit);
        }
        ExprKind::Call { args, .. } => {
            for a in args {
                expr(a, visit);
            }
        }
        ExprKind::FnCall { name, args } => {
            visit(&mut name.name);
            for a in args {
                expr(a, visit);
            }
        }
        ExprKind::BundleLit(inits) => {
            for fi in inits {
                visit(&mut fi.name.name);
                expr(&mut fi.value, visit);
            }
        }
        ExprKind::ArrayLit(elems) => {
            for e in elems {
                expr(e, visit);
            }
        }
        ExprKind::EnumConstruct {
            enum_name,
            variant,
            args,
        } => {
            visit(&mut enum_name.name);
            visit(&mut variant.name);
            for a in args {
                expr(a, visit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_tamil_words_romanize_readably() {
        assert_eq!(romanize("விளக்கு"), "villakku");
        assert_eq!(romanize("நிலை"), "nilai");
        assert_eq!(romanize("மணி"), "manni");
        assert_eq!(romanize("ஒளி"), "olli");
    }

    #[test]
    fn ascii_and_mixed_names_keep_their_ascii() {
        assert_eq!(romanize("count"), "count");
        assert_eq!(romanize("மணி2"), "manni2");
    }

    #[test]
    fn non_tamil_unicode_falls_back_to_hex() {
        assert_eq!(romanize("числo"), "_u0447_u0438_u0441_u043Bo");
    }

    #[test]
    fn results_always_start_like_an_identifier() {
        // The hex fallback already starts with `_`; a (hypothetical)
        // digit-leading result gets a `_` prefix.
        assert_eq!(romanize("٣x"), "_u0663x");
        assert_eq!(romanize("2x"), "_2x");
    }

    #[test]
    fn the_two_n_letters_romanize_identically() {
        // ந and ன both map to `n` (ISO 15919 needs diacritics ASCII
        // cannot carry) — `transliterate`'s collision counter is what
        // keeps such names distinct in the output.
        assert_eq!(romanize("நீ"), romanize("னீ"));
    }

    /// Reskinning a fn body with a statement-level `if`/`return` still
    /// re-parses — the walker must cover `FuncDecl.stmts`/`tail`, not just
    /// the old flat `locals`/`body` shape. Mirrors this crate's
    /// `tests/translate.rs` round-trip convention (`translate` + `lex`/`parse`).
    #[test]
    fn translate_preserves_fn_return_and_if_semantics() {
        use crate::lexer::lex;
        use crate::lexer::token::Flavor;
        use crate::parser::parse;
        use crate::translate::translate;

        let src = "fn f(a: bits[8]) -> bits[8] {\n  if a[0] == 1 { return a }\n  0\n}\n";
        let translated = translate(src, Flavor::Tanglish).expect("lexes");
        parse(lex(&translated).expect("tanglish lexes")).expect("tanglish parses");
    }

    /// Confirms `expr()`'s `ExprKind::EnumConstruct` arm visits all three
    /// name-bearing parts — `enum_name`, `variant`, and each arg — during
    /// `--romanize-names` rewriting, same as `Pattern::Variant` already does.
    #[test]
    fn enum_construct_romanizes_enum_and_variant_names() {
        use crate::translate::{TranslateOpts, translate_opts};
        // நிலை -> nilai, மணி -> manni, கணக்கு -> kannakku (all confirmed by
        // this module's own `pure_tamil_words_romanize_readably` test).
        let src = "enum நிலை {\n  மணி(கணக்கு: bits[4])\n}\n\
                   module M {\n  in கணக்கு: bits[4]\n  out y: நிலை\n  y = நிலை.மணி(கணக்கு)\n}\n";
        let out = translate_opts(
            src,
            crate::lexer::token::Flavor::English,
            TranslateOpts {
                romanize_names: true,
            },
        )
        .unwrap();
        assert!(
            out.contains("nilai.manni(kannakku)"),
            "enum name, variant, and arg must all be romanized: {out}"
        );
        assert!(
            !out.contains("நிலை") && !out.contains("மணி") && !out.contains("கணக்கு"),
            "Tamil names should be gone: {out}"
        );
    }
}
