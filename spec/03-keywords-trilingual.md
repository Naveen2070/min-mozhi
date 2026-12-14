# Min-Mozhi - Trilingual Keyword Design

> **Spec v0.2.28.**
> One grammar, three keyword skins: English, Tanglish (romanized Tamil), Tamil script.
> All three columns of one keyword table are live today - Tamil script needed no
> extra engineering, since the lexer already recognizes all three spellings from
> the same table.

---

## 1. The Mechanism

The lexer holds **one keyword table with three columns**. Every keyword token
(e.g. `KW_MODULE`) has up to three spellings. The lexer recognizes the union
of all three columns at all times:

- **No file-level mode, no pragma, no special extension.** Any flavor - or a
  mix - compiles. Mixing is the _migration path_: a learner starts in English
  and swaps keywords one at a time without ever breaking the build.
- The three columns are kept **disjoint** (no spelling appears in two columns),
  so there is never ambiguity.
- Tamil-script keywords never collide with identifiers in practice; if a user
  identifier matches a keyword spelling, the compiler error names all three
  spellings so the rule is learnable.
- **Universal vocabulary** - identical in all flavors, never translated:
  - all operators and punctuation (`+%`, `<-`, `=>`, `&&`, `{}`, …)
  - type names: `bit`, `bits`, `signed`, `int`, `bool`
  - built-ins: `extend`, `trunc`, `signed()`, `unsigned()`, `min`, `max`, `abs`,
    `nand`, `nor`, `xnor`, `clog2`
  - numbers and literals (ASCII digits only)
  - **exception (G1-x):** the logical keyword aliases `and/or/not` _are_
    translated - they alias the universal symbols `&&`/`||`/`!`
    This keeps the translation surface to ~25 words and means any Min-Mozhi
    programmer can read any flavor's _structure_ at a glance.

### Romanization policy (Tanglish column)

There is no standard Tamil romanization, so Min-Mozhi fixes one:

- **Simple phonetic, no diacritics** - spell as a TN student would type in a
  chat message.
- **Exactly one canonical spelling per keyword.** No spelling-variant
  aliases - variants breed dialects. Near-miss spellings get a
  _did-you-mean_ compiler suggestion instead (`etram` → "did you mean
  `yetram`?"). This is distinct from deliberate **synonym aliases** (see
  "Aliases" below), which are separate words, not alternate spellings.

### Word-selection criteria (in order)

1. A student - or any Tamil-speaking HDL developer - recognizes it in a technical
   context.
2. **Aligns with TN SCERT school-textbook technical vocabulary** where a
   textbook term exists.
3. Short enough to type comfortably.

### Review & governance

- Reviewers: native-speaker engineers and developers (the initial panel),
  growing to a community panel post-release.
- Final say: panel majority wins - even over the maintainers' preference - once
  a panel exists; until then the maintainers and available native speakers decide.
- The table is a **data file** (`lang/keywords.toml` in the compiler), so word
  changes are data changes, reviewable without touching code.

### Tooling

- `mimz translate file.mimz --to english|tanglish|tamil` - lossless,
  token-level keyword rename. Comments and identifiers untouched.
- `mimz fmt` - can normalize a file to one flavor; `--strict` also warns on
  mixed flavors (mixing stays legal - it is the learning path). Implemented
  2026-06-14: in-place, lossless (the `translate` token reskin); default target
  is the file's predominant flavor, `--to` overrides; `--strict` warns + exits
  non-zero on a mixed file (still normalizing it).
- Error messages are emitted in the flavor the file predominantly uses
  (`--lang` flag overrides). Implemented 2026-06-14 (`crates/mimz-core/src/morph.rs`,
  `check`/`compile`/`eval`); the localized catalog itself is panel-gated - see
  `04-grammar-engine.md` section 5.

### Identifiers

Unicode identifiers are legal in every flavor - `reg எண்ணி: bits[8] = 0`
is valid even in an otherwise-English file.

---

## 2. Keyword Table - v1 (FINALIZED)

> ✅ **Status: keyword set v1, FINALIZED** by native-speaker review (2026-06-15,
> Phase 0 closed). English column frozen. Spellings may change in a future v2;
> `lang/keywords.toml` carries `version = 1`. This table mirrors `lang/keywords.toml`
> exactly (`tests/grammar_sync.rs` enforces it).

| Token         | English    | Tanglish        | Tamil        | Notes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------- | ---------- | --------------- | ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| KW_MODULE     | `module`   | `thoguthi`      | `தொகுதி`     | standard CS-textbook word for "module"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| KW_IN         | `in`       | `ulleedu`       | `உள்ளீடு`      | "input" - precise port direction (v1: was `உள்`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| KW_OUT        | `out`      | `veliyeedu`     | `வெளியீடு`    | "output" - exact counterpart to உள்ளீடு (v1: was `வெளி`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| KW_WIRE       | `wire`     | `kambi`         | `கம்பி`       | literal "wire"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| KW_REG        | `reg`      | `pathivedu`     | `பதிவேடு`    | "register" - exact CS term (v1: was `நிலை`/"state")                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| KW_MEM        | `mem`      | `ninaivagam`    | `நினைவகம்`    | "memory" - `mem m: bits[W][DEPTH]` (RAM/array); Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| KW_CLOCK      | `clock`    | `thudippu`      | `துடிப்பு`    | "pulse/beat" - a clock is a pulse (v1: was `கடிகாரம்`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| KW_RESET      | `reset`    | `meettamai`     | `மீட்டமை`      | "restore/reset" (standard UI/CS term)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| KW_ASYNC      | `async`    | `otthisaivatra` | `ஒத்திசைவற்ற`  | "non-synchronous" - `async reset rst` (negation of synchrony `ஒத்திசைவு`); Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                                                                              |
| KW_ON         | `on`       | `pothu`         | `போது`       | "when/at the time of" (trails in thamizh order)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| KW_RISE       | `rise`     | `yetram`        | `ஏற்றம்`       | "ascent/rise" - `on rise(clk)` (posedge)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| KW_FALL       | `fall`     | `irakkam`       | `இறக்கம்`      | "descent/fall" - `on fall(clk)` (negedge); Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| KW_IF         | `if`       | `enil`          | `எனில்`       | conditional particle - natural trailing "if" in thamizh order (v1: was `என்றால்`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| KW_ELSE       | `else`     | `illaiyenil`    | `இல்லையெனில்`  | "otherwise" - mirrors எனில் (v1: was `இல்லையேல்`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| KW_MATCH      | `match`    | `thernthedu`    | `தேர்ந்தெடு`   | "select/choose" (verb) - reads as a clause in thamizh order (v1: was `பொருத்து`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| KW_ENUM       | `enum`     | `vagai`         | `வகை`        | "kind/category"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| KW_LET        | `let`      | `amai`          | `அமை`        | "set up" - instantiates a module (v1: was `வை`). EN `let` binds an instance, not a variable (spec/02 section 1.5)                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| KW_CONST      | `const`    | `maarili`       | `மாறிலி`     | "constant" - exact math/science term (v1: was `மாறா`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| KW_REPEAT     | `repeat`   | `meendum`       | `மீண்டும்`      | "again" - compile-time generation (the unroll loop)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| KW_FOREACH    | `foreach`  | `ovvondraga`    | `ஒவ்வொன்றாக`   | "one by one, each" - sugar over `repeat`/`loop`: `foreach <var> in <source> { ... }`, `<source>` a `lo..hi` range or an array/`mem`-typed signal; Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                      |
| KW_IMPORT     | `import`   | `serkka`        | `சேர்க்க`      | en alias: `include`; "to add/include"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| KW_TRUE       | `true`     | `mei`           | `மெய்`        | boolean true - standard CS/math term (v1: was `உண்மை`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| KW_FALSE      | `false`    | `poi`           | `பொய்`        | boolean false                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| KW_TEST       | `test`     | `sodhanai`      | `சோதனை`      | "test/experiment"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| KW_FOR (test) | `for`      | `kaaga`         | `க்காக`       | "for the sake of" - **binds** a module in a test (NOT a loop; `repeat` is the loop)                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| KW_TICK       | `tick`     | `kanam`         | `கணம்`        | "moment/instant" - a discrete time step (v1: was `தட்டு`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| KW_EXPECT     | `expect`   | `uruthisei`     | `உறுதிசெய்`   | "ensure/assert" - hardware assertion (v1: was `எதிர்பார்`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| KW_AND        | `and`      | `mattrum`       | `மற்றும்`      | alias of universal `&&` (G1-x)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| KW_OR         | `or`       | `alladhu`       | `அல்லது`      | alias of universal `\|\|`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| KW_NOT        | `not`      | `alla`          | `அல்ல`        | alias of universal `!` (v1: was `இல்லா`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| KW_SYNTAX     | `syntax`   | `ilakkanam`     | `இலக்கணம்`     | grammar-engine directive (Layer 2): `syntax thamizh` (section 04)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| KW_THAMIZH    | `thamizh`  | `thamizh`       | `தமிழ்`       | the `thamizh-order` profile name; en==tanglish, Tamil script `தமிழ்`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| KW_FN         | `fn`       | `saarbu`        | `சார்பு`      | combinational user-defined function (`fn f(…) -> T`); en alias: `function`; Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                                                                            |
| KW_DEFAULT    | `default`  | `iyalbu`        | `இயல்பு`      | priority-lowest sequential assignment in `on` blocks (`default NAME <- EXPR`); Tanglish/Tamil PROVISIONAL, pending native review (R11)                                                                                                                                                                                                                                                                                                                                                                                                                            |
| KW_BUNDLE     | `bundle`   | `kattai`        | `கட்டை`       | "bundle/block" - named group of signals (`bundle Foo { fields }`); Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| KW_RETURN     | `return`   | `thirumbu`      | `திரும்பு`    | "return/turn back" - priority-selected result in a `fn` body, not a silicon early-exit (`return EXPR`); Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                                                |
| KW_LOOP       | `loop`     | `suzhal`        | `சுழல்`       | "cycle/loop" - bounded compile-time unroll usable inside `on` blocks and `fn` bodies (distinct from `repeat`, which stays item-level only); Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                            |
| KW_SYNC       | `sync`     | `othisai`       | `ஒத்திசை`     | "synchronized" (positive form of `async`'s `ஒத்திசைவற்ற`) - module-item-level `sync loop <name> on rise(clk) (var: lo..hi) -> result: ty = init { body }`, a cycle-iterating FSM+counter loop (`hi - lo + 1` clock cycles, constant hardware); **dual-purpose token** - also used for CDC synchronizer builtin-namespace calls (`sync.double_flop(...)`, `sync.pulse(...)`); disambiguated by the token following `sync` (`loop`/`suzhal`/`சுழல்` vs `.`), so no grammar conflict, see Changelog v0.2.22; Tanglish/Tamil PROVISIONAL, pending native review (R9/R11) |
| KW_SIM        | `sim`      | `paavnai`       | `பாவனை`      | "simulation/emulation" - `sim { ... }` block inside a `test` block, binds ports to virtual peripherals for hardware emulation (`mimz test --emulate`); simulation-only, never reaches the emitter; Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                     |
| KW_BIND       | `bind`     | `inai`          | `இணை`        | "connect/bind" - `bind <port> -> <peripheral>(args)` inside a `sim` block; Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                                                                             |
| KW_SPEED      | `speed`    | `vegam`         | `வேகம்`       | "speed" - `speed hz\|khz\|mhz(n)` inside a `sim` block, sets real-time throttling; Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                                                                     |
| KW_EXTERN     | `extern`   | `anniya`        | `அன்னிய`      | "foreign/external" - Verilog FFI (Phase 2+); echoes "Foreign Function Interface"; Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                                                                      |
| KW_ASSERT     | `assert`   | `valiyuruthu`   | `வலியுறுத்து` | "affirm/insist" - hard runtime invariant (GAP-6): `assert(cond)` / `assert(cond, "msg")` in a module body or inside `on rise(clk) { }`; Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                                                |
| KW_COVER      | `cover`    | `alavidu`       | `அளவிடு`     | "measure" - functional-coverage hit counter (GAP-6 follow-up): `cover(cond)` / `cover(cond, "label")` in a module body or inside `on rise(clk) { }`; never fails a run; Tanglish/Tamil PROVISIONAL, pending native review (R9/R11)                                                                                                                                                                                                                                                                                                                                |
| KW_PIPELINE   | `pipeline` | `kuzhaai`       | `குழாய்`      | "pipe" - `wire p = pipeline(expr, stages = N, clock = c)`: `expr` delayed N rising edges of `c`; Tanglish/Tamil are PLACEHOLDERS chosen by the assistant (2026-12-14), NOT native-reviewed - the maintainer will pick the real words (R9/R11)                                                                                                                                                                                                                                                                                                                     |

### Reserved words

Set aside for future features - using one as an identifier is a compile
error (E1005) explaining why. They live in the `reserved` list in
`lang/keywords.toml`, above the keyword tables:

| Reserved     | Held for                                                                                                                        |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------- |
| `inout`      | top-level bidirectional pads (Phase 2)                                                                                          |
| `struct`     | orphaned - original purpose (bundles/interfaces) shipped as `bundle` (2026-07-16); no feature currently claims this reservation |
| `secret`     | explicit information-flow types (v0.3 G5)                                                                                       |
| `declassify` | the only `secret`→public escape (v0.3 G5)                                                                                       |
| `interface`  | named port bundles (v0.3 backlog)                                                                                               |
| `chan`       | handshake channels (v0.3 backlog)                                                                                               |
| `prove`      | formal/temporal assertions (v0.3 backlog)                                                                                       |
| `await`      | handshake sequencing (v0.3 backlog)                                                                                             |
| `fixed`      | fixed-point arithmetic type (section 8 triage)                                                                                  |
| `requires`   | caller-side precondition contract (section 8)                                                                                   |
| `ensures`    | module postcondition contract (section 8)                                                                                       |

Reserved words are untranslated until their feature lands (no Tamil
words before the native-speaker review - same rule as aliases).

### Aliases

A column may carry deliberate **synonym aliases** in addition to its
canonical word - listed per column in `lang/keywords.toml` (e.g. `en_aliases`),
never invented by the compiler.

- An alias lexes to the exact same token as the canonical word, so nothing after
  the lexer can tell them apart.
- Tooling (`mimz translate`, `mimz fmt`) normalizes aliases to the canonical
  spelling.
- Aliases are keywords: their words stop being legal identifiers.

Current aliases (v0.2.1):

| Keyword   | Column | Alias      | Why                                                        |
| --------- | ------ | ---------- | ---------------------------------------------------------- |
| KW_IMPORT | en     | `include`  | both verbs are common; either should "just work"           |
| KW_FN     | en     | `function` | longer form is familiar to developers from other languages |

The Tanglish/Tamil columns carry no aliases until the native-speaker
review (section "Review & governance") - no new Tamil words before that.

**Word-order caveat:** this layer keeps one fixed (English-derived) order, so
`on rise(clk)` becomes `pothu yetram(clk)` - understandable, but not idiomatic
Tamil syntax (Tamil is SOV: "clk ஏறும்போது").

Natural Tamil word order is **Layer 2 - the Grammar Engine**
(`04-grammar-engine.md`, Phase 1.8), which adds a `thamizh-order` parser profile
(`yetram(clk) pothu { }`, `<cond> enil { }`) over the same AST. Both layers
have shipped - Layer 2 landed in Phase 1.8 (`04-grammar-engine.md`, closed
2026-06-16).

---

## 3. The Same Counter, Three Ways

**English:**

```mimz
module Counter(WIDTH: int = 8) {
  clock clk
  reset rst
  out count: bits[WIDTH]

  reg value: bits[WIDTH] = 0

  on rise(clk) {
    value <- value +% 1
  }

  count = value
}
```

**Tanglish:**

```mimz
thoguthi Counter(WIDTH: int = 8) {
  thudippu clk
  meettamai rst
  veliyeedu count: bits[WIDTH]

  pathivedu value: bits[WIDTH] = 0

  pothu yetram(clk) {
    value <- value +% 1
  }

  count = value
}
```

**Tamil:**

```mimz
தொகுதி Counter(WIDTH: int = 8) {
  துடிப்பு clk
  மீட்டமை rst
  வெளியீடு count: bits[WIDTH]

  பதிவேடு value: bits[WIDTH] = 0

  போது ஏற்றம்(clk) {
    value <- value +% 1
  }

  count = value
}
```

**Mixed (legal - the migration path in action):**

```mimz
module Counter(WIDTH: int = 8) {
  clock clk
  reset rst
  veliyeedu count: bits[WIDTH]     // out → veliyeedu, rest still English

  pathivedu value: bits[WIDTH] = 0 // reg → pathivedu

  on rise(clk) {
    value <- value +% 1
  }

  count = value
}
```

---

## 4. Implementation Notes (for the Rust lexer)

- One `phf`/static map: `spelling → KeywordToken`, populated from all three
  columns of a single source-of-truth table (`lang/keywords.toml` in the repo, so
  community review of word choices is a data change, not a code change).
- Tokenizer normalizes nothing - exact-match on the spelling, after standard
  Unicode NFC normalization of the source.
- Near-miss detection (edit distance ≤ 2 against the Tanglish column) powers
  _did-you-mean_ suggestions per the romanization policy.
- `mimz translate` = lex → re-emit tokens, swapping keyword spellings,
  preserving all trivia (comments, whitespace).
- Lexer records which flavor each keyword used → drives default error-message
  language, `mimz fmt` flavor detection, and the `--strict` mixed-flavor warning.

---

## Changelog

- **v0.2.28 (2026-12-14):** Promoted `pipeline` from **reserved** to an active
  keyword (R11, reversed): `[keywords.pipeline]` with PLACEHOLDER Tanglish
  `kuzhaai` and Tamil `குழாய்`, grammar rule, lexer test. The spellings are not
  native-reviewed; the maintainer will replace them. The construct is
  `pipeline(expr, stages = N, clock = c)` as a wire's value (spec/02 section 1.3).

- **v0.2.27 (2026-07-21):** The CDC half of `sync`'s dual purpose (reserved
  by the v0.2.22 entry below) is now implemented: `sync.double_flop`/
  `sync.pulse` clock-domain-crossing synchronizer primitives
  (spec/02-syntax-and-grammar.md section 1.2b, new). The parser's disambiguation
  rule the v0.2.22 entry predicted - `sync` followed by `loop`/`suzhal`/
  `சுழல்` is the sync-loop construct, `sync` followed by `.` is a CDC
  call - is exactly what shipped; no grammar collision, no re-reservation
  needed. `sync.double_flop(signal, src_clock, dst_clock)` and
  `sync.pulse(signal, src_clock, dst_clock)` are ordinary builtin-namespace
  calls, 1-bit signals only; handshake protocols and async FIFOs remain
  future work. `docs/log/2026-07-21.md`.
- **v0.2.22 (2026-07-06):** Promoted `sync` from **reserved** to active
  keyword KW_SYNC for the module-item `sync loop`/`sync suzhal`/`sync
சுழல்` cycle-iterating FSM+counter loop (spec/02 `sync loop` section,
  Spec 4 design). This table's reserved row (added pre-v0.1.0 freeze) held
  `sync` for a single documented purpose - CDC (clock-domain-crossing)
  synchronizer primitives, planned as `sync.<method>(...)` builtin-namespace
  calls (`docs/Ideas/language_plan.md`, still unimplemented). `sync loop`
  claims the same token for an unrelated feature (iteration, not domain
  crossing). Resolution: **`sync` is dual-purpose, not conflicting** - the
  parser disambiguates by the token immediately after `sync` (`loop`/
  `suzhal`/`சுழல்` → sync-loop construct, `.` → future CDC call), so no
  grammar collision exists. This row documents that decision so the
  reservation isn't silently double-booked; when CDC synchronizers are
  designed, cross-reference this entry rather than re-reserving `sync`.
  Tanglish `othisai` / Tamil `ஒத்திசை` are **PROVISIONAL** placeholders
  pending native-speaker review (R9/R11). Removed `sync` from the reserved
  table.
- **v0.2.21 (2026-07-05):** Promoted `loop`/`suzhal`/`சுழல்` from **reserved**
  to active keyword KW_LOOP for the bounded compile-time-unrolled loop usable
  inside `on` blocks and `fn` bodies (spec/02 v0.2.22, section 1.15) -
  distinct from `repeat`, which stays item-level only. `suzhal`/`சுழல்` had
  been reserved since keyword-set v1 for exactly this future "controlled
  `for`-loop"; the table row and the `reserved` list removal (`lang/keywords.toml`)
  landed as part of the parser work, this entry documents that promotion.
  Tanglish `suzhal` / Tamil `சுழல்` remain **PROVISIONAL** placeholders
  pending native-speaker review (R9/R11), same status as `return`/`bundle`/
  `default`. Removed `suzhal`/`சுழல்` from the reserved table.
- **v0.2.20 (2026-07-04):** Documents keyword `return` (`KW_RETURN`) for
  `return EXPR` in statement-based `fn` bodies (spec/02 v0.2.20). The
  keyword itself, its grammar wiring, and this table's row landed
  incrementally over the course of the `return`/statement-`fn`-body
  migration - the row was already present (added as a doc-sync side-fix
  partway through that work) but described `return` as an "early-return,"
  language this entry tightens: `return` is a priority-selected result,
  not a silicon early-exit - no branch is skipped, only which
  already-computed result is selected first. Tanglish `thirumbu` / Tamil
  `திரும்பு` remain **PROVISIONAL** placeholders pending native-speaker
  review (R9/R11). `return` was never in the `reserved` list - a fresh
  addition, not a promotion.
- **v0.2.17 (2026-06-30):** Promoted `default` from **reserved** to active
  keyword KW_DEFAULT for priority-lowest sequential assignments
  (`default NAME <- EXPR` inside `on` blocks - spec/02 v0.2.17 section 1.8b).
  Tanglish `iyalbu` / Tamil `இயல்பு` are **PROVISIONAL** placeholders
  pending native-speaker review (R11). Removed `default` from the reserved
  table; covered by E0809–E0810 checker suite. Additive.
- **v0.2.12 (2026-06-27):** Promoted `fn` / `function` from **reserved** to an
  active keyword KW_FN for combinational user-defined functions
  (`fn f(params) -> T { body }` - spec/02 v0.2.14). Its Tanglish/Tamil spellings -
  `saarbu` / `சார்பு` (the Tamil mathematical term for "function") - are
  **PROVISIONAL** dev/testing placeholders pending native-speaker review (R9/R11).
  Removed `fn`/`function` from the reserved list; added the alias `function`
  (`en_aliases`). Covered by the `fn_mac` four-flavor example and E0801–E0805
  checker suite. Additive to the keyword set (version stays v1 - no canonical
  spelling changed, only a promotion from reserved to active).
- **v0.2.11 (2026-06-22):** Reserved `extern` for a future external-Verilog /
  black-box-IP module construct (`docs/Ideas/architectural_ideas.md` idea 3;
  the architecture open question "External Verilog module wrapping construct").
  The feature is additive/edition-safe and lands Phase 2+, but the keyword is
  reserved pre-v0.1.0 freeze so no program can claim `extern` as an identifier
  (R11). English-only until the feature lands and native review supplies the
  Tamil/Tanglish spellings. Added to the reserved table + `lang/keywords.toml`
  reserved list + the grammar invalid pattern + lexer test (the R11 pipeline).
- **v0.2.10 (2026-06-17):** Promoted `async` from **reserved** to an active keyword
  KW_ASYNC for the asynchronous-reset modifier (`async reset rst`; A5, Verilog
  `always @(… or posedge rst)`). Its Tanglish/Tamil spellings - `otthisaivatra` /
  `ஒத்திசைவற்ற` ("non-synchronous", the negation of synchrony `ஒத்திசைவு`) - are
  **PROVISIONAL** dev/testing placeholders pending native-speaker review (R9/R11),
  used provisionally so the four-flavor tooling works before the v0.1.0 freeze.
  Removed `async` from the reserved table; added the grammar keyword rule + lexer
  test (the R11 pipeline, reversed).
- **v0.2.9 (2026-06-17):** Promoted `mem` from **reserved** to an active keyword
  KW_MEM for memories (`mem m: bits[W][DEPTH] = init`; A4, Verilog packed-element
  `reg`). Its Tanglish/Tamil spellings - `ninaivagam` / `நினைவகம்` (the established
  Tamil term for computer "memory", pairing with `reg`/`pathivedu` = "ledger") -
  are **PROVISIONAL** dev/testing placeholders pending native-speaker review
  (R9/R11), used provisionally so the four-flavor tooling works before the v0.1.0
  freeze. Removed `mem` from the reserved table; added the grammar keyword rule +
  lexer test (the R11 pipeline, reversed).
- **v0.2.8 (2026-06-17):** Promoted `fall` from **reserved** to an active keyword
  KW_FALL for falling-edge `on fall(clk)` blocks (A3, Verilog `negedge`). Its
  Tanglish/Tamil spellings - `irakkam` / `இறக்கம்` ("descent", the antonym of
  `yetram`/`ஏற்றம்` = "ascent") - are **PROVISIONAL** dev/testing placeholders
  pending native-speaker review (R9/R11), used provisionally so the four-flavor
  tooling works before the v0.1.0 freeze. Removed `fall` from the reserved table;
  added the grammar keyword rule + lexer test (the R11 pipeline, reversed).
- **v0.2.7 (2026-06-16):** Reserved `async` to pair with the already-reserved
  `await` (async/await, v0.3 backlog). Reserved pre-v0.1.0 freeze so no program
  can claim it (E1005); English-only until the feature lands and native review
  supplies Tamil (R11). This keeps open the Phase 1.5 sub-decision of whether the
  `await clk.cycles(n)` test-timing form needs an `async` test-block marker.
- **v0.2.6 (2026-06-16):** Reserved `fn` and `function` for a future
  combinational-function construct (Phase 2 RTL parity; also unblocks the pipe
  `|>` operator). Both spellings reserved pre-v0.1.0 freeze so no program can
  claim either (E1005); English-only until the feature lands and native review
  supplies Tamil (R11). Closes the last keyword-namespace gap before the freeze.
- **v0.2.5 (2026-06-13):** Promoted `syntax` / `ilakkanam` / `இலக்கணம்` from
  reserved to active keyword KW_SYNTAX, and added KW_THAMIZH
  (`thamizh` / `thamizh` / `தமிழ்`) - the `syntax thamizh` grammar-engine
  directive (Layer 2, section 04) lands its first slice in Phase 1.8 (the
  `rise(clk) on { }` clocked-block flip). The profile name `thamizh` is
  identical in the English and Tanglish columns (no distinct English word); the
  loader now permits one spelling to repeat across columns of the SAME keyword.
- **v0.2.4 (2026-06-13):** Reserved three section 8 deep-triage words - `fixed`
  (fixed-point arithmetic), `requires` / `ensures` (boundary contracts) -
  so v0.1 programs cannot claim them (E1005). Namespace protection ahead of
  the v0.1.0 freeze; English-only until each feature lands (rationale in
  `docs/Ideas/language_plan.md` section 9).
- **v0.2.3 (2026-06-12):** Reserved the eight v0.3 backlog words
  (`secret`, `declassify`, `default`, `pipeline`, `interface`, `chan`,
  `prove`, `await`) so v0.1 programs cannot claim them as identifiers
  (E1005). English-only - untranslated until each feature lands, per the
  reserved-words rule above.
- **v0.2.2 (2026-06-12):** Reserved-words table added (the eight words
  the `reserved` list in `lang/keywords.toml` holds, each with the feature it
  waits for) - completeness audit; no word changes. The loader now also
  panics at startup if a required `[keywords.*]` entry is MISSING (the
  unknown-key panic only guarded the other direction).
- **v0.2.1 (2026-06-11):** Synonym-alias mechanism (per-column
  `*_aliases` lists in `lang/keywords.toml`); first alias: en `include` for
  KW_IMPORT. Clarified that the one-canonical-spelling rule bans spelling
  variants, not deliberate synonyms.
- **v0.2 (2026-06-10):** CLI/extension → `mimz`/`.mimz`. Romanization policy
  (one canonical phonetic spelling, did-you-mean), word-selection criteria
  incl. TN SCERT alignment, review/governance section (panel majority).
  Removed KW_FALL (reserved). Added KW_REPEAT, KW_TICK, KW_EXPECT.
  `and/or/not` reclassified as translated aliases of universal `&&`/`||`/`!`
  (resolves the v0.1 universality contradiction).
- **v0.1 (2026-06-10):** Initial draft.
