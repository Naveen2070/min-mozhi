//! Module bodies: the `module` declaration, the per-item dispatch in a
//! module body, and `port` declarations.

use super::super::infer::Sig;
use super::super::*;

impl Parser {
    // ---------- modules ----------

    /// `module = "module" ident [ "(" paramList ")" ] "{" { moduleItem } "}"`
    pub(super) fn module(&mut self) -> Option<Module> {
        let start = self.bump().span; // module
        let name = self.ident("a module name")?;
        let mut params = Vec::new();
        if self.eat(&TokKind::LParen) {
            loop {
                self.skip_newlines();
                if self.eat(&TokKind::RParen) {
                    break;
                }
                let pname = self.ident("a parameter name")?;
                self.expect(TokKind::Colon, "`:` then `int` or `bool`")?;
                let ty = self.param_ty()?;
                let default = if self.eat(&TokKind::Assign) {
                    Some(self.expr()?)
                } else {
                    None
                };
                params.push(Param {
                    name: pname,
                    ty,
                    default,
                });
                self.skip_newlines();
                if !self.eat(&TokKind::Comma) {
                    self.expect(TokKind::RParen, "`,` or `)` in the parameter list")?;
                    break;
                }
            }
        }
        self.expect(TokKind::LBrace, "`{` to start the module body")?;
        self.sigs.clear();
        let mut items = Vec::new();
        let end = loop {
            self.skip_newlines();
            if let TokKind::RBrace = self.peek_kind() {
                break self.bump().span;
            }
            if let TokKind::Eof = self.peek_kind() {
                let span = self.peek().span;
                self.error(
                    span,
                    "E1101",
                    format!("module `{}` is missing its closing `}}`", name.name),
                    "add a closing `}` after the last item — every `module` block must be closed",
                );
                break span;
            }
            let start = self.peek().span;
            match self.module_item() {
                Some(item) => self.push_module_item(&mut items, item),
                None => {
                    self.sync_to_newline();
                    items.push(ModuleItem::Error(self.span_since(start)));
                }
            }
        };
        Some(Module {
            name,
            params,
            items,
            span: start.join(end),
        })
    }

    /// Add `item` to a module body, preceded by whatever it expanded into.
    pub(super) fn push_module_item(&mut self, items: &mut Vec<ModuleItem>, item: ModuleItem) {
        items.append(&mut self.extra);
        items.push(item);
    }

    /// One item in a module body, dispatched on the leading keyword.
    /// A leading identifier means a combinational drive (`lhs = rhs`) —
    /// `lhs <- rhs` outside an `on` block is caught here with a teaching
    /// error rather than a generic parse failure.
    pub(super) fn module_item(&mut self) -> Option<ModuleItem> {
        let item = self.module_item_raw()?;
        // Remember the declared type, for wire type inference below it.
        match &item {
            ModuleItem::Port { name, ty, .. }
            | ModuleItem::Wire { name, ty, .. }
            | ModuleItem::Reg { name, ty, .. } => {
                self.sigs.insert(name.name.clone(), Sig::Value(ty.clone()));
            }
            ModuleItem::Mem { name, ty, .. } => {
                self.sigs.insert(name.name.clone(), Sig::Mem(ty.clone()));
            }
            _ => {}
        }
        Some(item)
    }

    fn module_item_raw(&mut self) -> Option<ModuleItem> {
        match self.peek_kind().clone() {
            TokKind::Kw(Kw::In) | TokKind::Kw(Kw::Out) => self.port(),
            TokKind::Kw(Kw::Clock) => {
                self.bump();
                let name = self.ident("a clock name")?;
                self.terminator();
                Some(ModuleItem::Clock(name))
            }
            TokKind::Kw(Kw::Reset) => {
                self.bump();
                let name = self.ident("a reset name")?;
                self.terminator();
                Some(ModuleItem::Reset {
                    name,
                    is_async: false,
                })
            }
            TokKind::Kw(Kw::Async) => {
                self.bump();
                self.expect(
                    TokKind::Kw(Kw::Reset),
                    "`reset` — `async` modifies a reset declaration (`async reset rst`)",
                )?;
                let name = self.ident("a reset name")?;
                self.terminator();
                Some(ModuleItem::Reset {
                    name,
                    is_async: true,
                })
            }
            TokKind::Kw(Kw::Wire) => {
                self.bump();
                let name = self.ident("a wire name")?;
                // `wire name = expr`: the type is worked out from `expr`.
                let written = if self.at(&TokKind::Assign) {
                    None
                } else {
                    self.expect(TokKind::Colon, "`:` then the wire's type")?;
                    Some(self.ty()?)
                };
                self.expect(
                    TokKind::Assign,
                    "`=` — every wire is driven where it is declared",
                )?;
                // `wire p = pipeline(expr, stages = N, clock = c)` expands to
                // stage registers; the wire reads the last one.
                let pipe = if self.at_kw(Kw::Pipeline) {
                    Some(self.pipeline_call()?)
                } else {
                    None
                };
                let init = match &pipe {
                    Some(p) => p.inner.clone(),
                    None => self.expr()?,
                };
                // Inferred before the line ends, so a failure recovers at the
                // right newline (not the next line's).
                let (ty, inferred) = match written {
                    Some(ty) => (ty, false),
                    None => (self.infer_wire_type(&name, &init)?, true),
                };
                let init = match pipe {
                    Some(p) => self.pipeline_items(&name, &ty, p),
                    None => init,
                };
                self.terminator();
                Some(ModuleItem::Wire {
                    name,
                    ty,
                    init,
                    inferred,
                })
            }
            TokKind::Kw(Kw::Reg) => {
                self.bump();
                let name = self.ident("a register name")?;
                self.expect(TokKind::Colon, "`:` then the register's type")?;
                let ty = self.ty()?;
                if !self.at(&TokKind::Assign) {
                    let span = self.peek().span;
                    self.error(
                        span,
                        "E1104",
                        format!("register `{}` has no reset value", name.name),
                        "every reg declares its reset value: `reg name: type = 0` — no uninitialized state (spec/02 section 1.2)",
                    );
                    return None;
                }
                self.bump(); // =
                let reset = self.expr()?;
                self.terminator();
                Some(ModuleItem::Reg { name, ty, reset })
            }
            TokKind::Kw(Kw::Mem) => {
                self.bump();
                let name = self.ident("a memory name")?;
                self.expect(TokKind::Colon, "`:` then the memory's element type")?;
                let full_ty = self.ty()?;
                // `ty()` now parses the trailing `[DEPTH]` itself as part of the
                // general array-type grammar (this plan's Task 2) — a `mem`
                // declaration's element-type-plus-depth is ALWAYS one `Type::Array`
                // at this point (`mem m: bits[8][4] = 0` parses `bits[8][4]` as
                // `Array { elem: Bits(8), len: 4 }` in the single `self.ty()` call
                // above). Unwrap it back into the SAME `ty`/`depth` fields
                // `ModuleItem::Mem` has always had — this keeps every downstream
                // consumer (checker, emitter) byte-for-byte unchanged; only this
                // parsing step is new.
                let (ty, depth) = match full_ty {
                    Type::Array { elem, len } => (*elem, *len),
                    other => {
                        self.error(
                            name.span,
                            "E1104",
                            format!(
                                "memory `{}` is missing its depth — memories are written `mem m: type[DEPTH] = 0`",
                                name.name
                            ),
                            "memories need an explicit depth suffix: `mem m: bits[8][256] = 0`",
                        );
                        (
                            other,
                            Expr {
                                kind: ExprKind::Int {
                                    value: 0u128.into(),
                                    raw: "0".into(),
                                },
                                span: name.span,
                            },
                        )
                    }
                };
                if !self.at(&TokKind::Assign) {
                    let span = self.peek().span;
                    self.error(
                        span,
                        "E1104",
                        format!("memory `{}` has no init value", name.name),
                        "every mem declares its init value: `mem m: bits[8][256] = 0` — every cell is initialized at power-on (spec/02 section 1.2)",
                    );
                    return None;
                }
                self.bump(); // =
                let init = self.expr()?;
                self.terminator();
                Some(ModuleItem::Mem {
                    name,
                    ty,
                    depth,
                    init,
                })
            }
            TokKind::Kw(Kw::Const) => {
                // One-token lookahead: `const if` → ConstIf block; else → const decl
                if matches!(
                    self.toks.get(self.pos + 1).map(|t| &t.kind),
                    Some(TokKind::Kw(Kw::If))
                ) {
                    self.const_if_block()
                } else {
                    Some(ModuleItem::Const(self.const_decl()?))
                }
            }
            TokKind::Kw(Kw::Enum) => Some(ModuleItem::Enum(self.enum_decl()?)),
            TokKind::Kw(Kw::Let) => {
                let start = self.peek().span;
                // `let {` → bundle destructure; else → instance.
                if matches!(
                    self.toks.get(self.pos + 1).map(|t| &t.kind),
                    Some(TokKind::LBrace)
                ) {
                    self.bump(); // let
                    self.bump(); // {
                    let mut bindings = Vec::new();
                    loop {
                        self.skip_newlines();
                        if self.eat(&TokKind::RBrace) {
                            break;
                        }
                        let bname = self.ident("a field name to bind")?;
                        // E0904: field rename `{ name: alias }` is not supported.
                        if self.at(&TokKind::Colon) {
                            let span = self.peek().span;
                            self.error(
                                span,
                                "E0904",
                                format!(
                                    "field rename `{{ {}: alias }}` is not supported; \
                                     use dot access instead: `wire alias = bus.{}`",
                                    bname.name, bname.name
                                ),
                                format!(
                                    "bundle destructure binds fields under their own names; give the wire its own name with `wire alias = bus.{}` instead",
                                    bname.name
                                ),
                            );
                            return None;
                        }
                        bindings.push(bname);
                        self.skip_newlines();
                        if !self.eat(&TokKind::Comma) {
                            self.skip_newlines();
                            self.expect(TokKind::RBrace, "`}` or `,` in destructure")?;
                            break;
                        }
                    }
                    self.expect(TokKind::Assign, "`=` after `}`")?;
                    let expr = self.expr()?;
                    let end = expr.span;
                    self.terminator();
                    Some(ModuleItem::BundleDestructure {
                        bindings,
                        expr,
                        span: start.join(end),
                    })
                } else {
                    self.inst()
                }
            }
            TokKind::Kw(Kw::On) => self.on_block(),
            TokKind::Kw(Kw::Rise | Kw::Fall) if self.profile == Profile::Thamizh => {
                self.on_block_thamizh()
            }
            TokKind::Kw(Kw::Sync) => {
                let start = self.bump().span; // sync
                self.expect(
                    TokKind::Kw(Kw::Loop),
                    "`loop` — `sync` modifies a loop declaration (`sync loop <name> on rise(clk) ...`)",
                )?;
                self.sync_loop_block(start)
            }
            TokKind::Kw(Kw::Assert) => self.assert_stmt().map(ModuleItem::Assert),
            TokKind::Kw(Kw::Cover) => self.cover_stmt().map(ModuleItem::Cover),
            TokKind::Kw(Kw::Repeat) => self.repeat_block(),
            TokKind::Kw(Kw::Foreach) => self.foreach_block(),
            TokKind::Ident(_) => {
                let lhs = self.lvalue()?;
                if self.at(&TokKind::LArrow) {
                    let span = self.peek().span;
                    self.error(
                        span,
                        "E1105",
                        "`<-` is only for registers inside an `on` block",
                        "combinational drives use `=`; sequential updates use `<-` inside `on rise(clk) { ... }` (spec/02 section 1.2)",
                    );
                    return None;
                }
                self.expect(TokKind::Assign, "`=` to drive this signal")?;
                let rhs = self.expr()?;
                self.terminator();
                Some(ModuleItem::Drive { lhs, rhs })
            }
            other => {
                let found = kind_name(&other);
                let span = self.peek().span;
                self.error(
                    span,
                    "E1101",
                    format!(
                        "expected a declaration or assignment in the module body, found {found}"
                    ),
                    "a module body item is a port (`in`/`out`), a declaration (`wire`/`reg`/`mem`/`const`/`enum`), an instance (`let`), or a drive (`name = expr`) — see spec/02 section 5",
                );
                None
            }
        }
    }

    fn const_if_block(&mut self) -> Option<ModuleItem> {
        let start = self.bump().span; // const
        self.bump(); // if
        self.expect(TokKind::LParen, "`(` after `const if`")?;
        let cond = self.expr()?;
        self.expect(TokKind::RParen, "`)`")?;
        let then = self.const_if_items("`const if`")?;
        let els = if self.at_kw(Kw::Else) {
            self.bump();
            Some(self.const_if_items("`else`")?)
        } else {
            None
        };
        let span = self.span_since(start);
        Some(ModuleItem::ConstIf {
            cond,
            then,
            els,
            span,
        })
    }

    fn const_if_items(&mut self, ctx: &str) -> Option<Vec<ModuleItem>> {
        self.expect(TokKind::LBrace, &format!("`{{` to start {ctx} body"))?;
        let mut items = Vec::new();
        loop {
            self.skip_newlines();
            match self.peek_kind() {
                TokKind::RBrace => {
                    self.bump();
                    break;
                }
                TokKind::Eof => {
                    let span = self.peek().span;
                    self.error(
                        span,
                        "E1101",
                        format!("{ctx} block is missing its closing `}}`"),
                        format!("add a closing `}}` after the last item — every {ctx} block must be closed"),
                    );
                    break;
                }
                _ => {
                    let start = self.peek().span;
                    match self.module_item() {
                        Some(i) => self.push_module_item(&mut items, i),
                        None => {
                            self.sync_to_newline();
                            items.push(ModuleItem::Error(self.span_since(start)));
                        }
                    }
                }
            }
        }
        Some(items)
    }

    /// `port = ("in" | "out") ident ":" type`
    ///
    /// `pub(super)` (not private): reused verbatim by `extern_module.rs`'s
    /// body-item dispatch, a sibling module under `parser::items`.
    pub(super) fn port(&mut self) -> Option<ModuleItem> {
        let dir = if self.bump().is_kw(Kw::In) {
            Dir::In
        } else {
            Dir::Out
        };
        let name = self.ident("a port name")?;
        self.expect(TokKind::Colon, "`:` then the port's type")?;
        let ty = self.ty()?;
        self.terminator();
        Some(ModuleItem::Port { dir, name, ty })
    }
}
