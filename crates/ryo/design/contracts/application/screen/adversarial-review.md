# Adversarial review: application/screen (bead ryo-fmx3.1.13.23.4.59, 28 Nov)
Reviewer: a fresh agent; wrote nothing here. Read: COMMON.md, this sheet.md and api.txt in full, review.md, perf-gains.tsv,
domain/table/spike.md, and the listings the interface names (table, symbols, relations, operators, plan, programs,
language, execute, store, lint). Code: TIP 2a207464c, read-only. "X" = `crates/ryo/crates/executor/src`, "CS" = `X/check_session`.

## Blocking
**A1. `ScreenFilePort::facts(&self, Relation) -> Facts<S::Reader<'_>>` cannot be implemented (api.txt:31 before the fix).**
Fill on first use means a call can write a new table (`TablePort::write(&mut self)`) and intern new words while readers
from earlier calls are still alive. The readers borrow the store (`TablePort::read(&'t self, ..)`, table api.txt:17),
and `symbols(&self) -> &Self::Symbols` lends the dictionary that the fill must change. Behind `&self`, execute would need
a `RefCell` around the store and the dictionary. A `Ref` guard cannot be returned as a `'_` borrow, so this is not
expressible without `unsafe`. The spike hit the same conflict (spike.md F3: "every routed function needed an explicit
block before the next `write`"). The tip has no lent reader at all: the screen's `read` closure copies a relation's
columns into the screen's own buffer (`CS/pairs.rs:294` `packet.columns(.., out)`, into `WitnessTables`), and it threads
the file's dictionary through as `&mut FileWords`.
Fix (applied): (1) per column, copy out: `column_into(&self, Relation, ColumnNumber, &mut Dictionary, &mut Vec<CellWord>)
-> Facts`. (2) Add a zero-copy probe for symbol columns with early exit, `any_word(&self, Relation, ColumnNumber,
impl FnMut(TextId) -> bool) -> Option<bool>`, which is the tip's `packet.any_symbol` (`CS/pairs.rs:246`). (3) The worker's
`&mut ryo_symbols::Dictionary` is an argument of `screen`. (4) `S`, `Symbols` and `symbols()` are gone, and `Facts`
loses its payload. Perf: one copy per (relation, column, file), as today, and no reader is built per cell or per
relation (spike F8: about 28 Ir each time one is built).

**A2. The screen cannot see partial reads without filling (row 12 lost, or wrong findings).** A program that reads any
relation read in part in this file is never excluded (`CS/pairs.rs:323`, `if partials.iter().any(|p|
b.facts.contains(&p.relation))`). That includes relations the witness never loads. The content screen retires a program
only if it reads no provider fact (`X/check_session.rs:1187`) and none of its reads is partial under the file's recovery
(`:1192`, `partial_of(&[], recovery, &rels)`). `Answered` needs no partial read anywhere in the file (`:1301`,
`!said.is_empty()`). The draft's only signal, `Facts::Unknown`, answers for a relation the screen fetches, and fetching
fills it. Fix (applied): `read_in_part(&self) -> &[Relation]`, one call per file, listing every cause: the provider's
partials, a failed read, unknown executable permission, and recovery's partial relations. Also
`ScreenLanguage.number: Option<LanguageNumber>`, so `prepare` reads each rule's `Programs::reads` (`filled`, `declared`)
for this language once.

**A3. Clause words cannot be bound through `&FrozenDictionary` (api.txt:23 before the fix).** `BoundSummary::bind(..,
|word| run.sym(word))` (`X/check_session.rs:966`) interns words that are not plan literals and so were never interned at
load: last segments of dotted literals (`t.rsplit(c).next()`, `X/pair_skip.rs:156`, from `Spelling::LastSegment`,
`X/check_session.rs:79`), kind and field names (`k:`/`f:` terms, `pair_skip.rs:332`; `run.kind_sym`, `:891`), and the
empty word (`pair_skip.rs:407`). `FrozenDictionary` only `find`s. A word it does not hold, compared by number with file
words that a worker's layer numbered, never matches, which means a wrong `Skip`. Treating such words as unknown instead
loses the screening. Fix (applied): `prepare(&Programs, &ScreenLanguage)` layers `Programs::symbols()`, interns its
words, freezes, and keeps the result; `Screens::symbols() -> &FrozenDictionary` is the base every worker's `Dictionary`
of this language must layer from. Numbers below the programs' count are unchanged (symbols api: "the same in every
layer of one frozen dictionary"). Needs execute (below).

**A4. `prepare` cannot build the witness program from `Programs::plan()`.** The witness compiler reads each step's typed
call and its inputs: `Builder::step(&FinishStep, &[Summary], &[FinishStep], &[&PlanExpression], ..)`
(`X/pair_summary.rs:1335-1341`), and `Checks::from_roots` reads `program.typed.steps[step]` and an antijoin's `left`
(`CS/pairs.rs:48`). `PhysicalPlan` lends only `demands`, `gate`, `node_count`, `node_kind`, `shape` and `summary`
(operators api.txt:250-255). It gives no node's call, arguments or inputs. Rows 35 and 21 (the screen derived from the
plan's steps, the glob visible to the screen) cannot be kept. Fix: needs operators (below). Decision 1 is rewritten to
match what operators already drafted: `Gate` and `StepSummary` are the operator's part, and `Gate` (AllOf, AnyOf, Never)
is the home of main's `PresenceMask`. Operators rejected a per-operator `Screening` (operators sheet.md:341), because
the screening `Builder` is language-aware.

**A5. `ScreenScratch::located(&self, RuleOrdinal)` cannot reach the certificate columns.** They are prepared data
(`self.program.exact[certificate].1.columns`, `CS/pairs.rs:386`), which is `Screens` in the draft, not scratch. Fix
(applied): `located(&self, &Screens, RuleOrdinal)`.

**A6. `words()` was specified as "the file's distinct words" (sheet.md:219, :236).** On the tip, `text` holds one run
word per tree position. `SyntaxText::at(index)` reads `self.symbols[self.ids[index]]` (`X/pair_checks.rs:147`), and the
evaluator tests `col.ids[p.0 as usize]` per position (`:583`). `LiteralPositions` maps a literal to its positions,
which is what an `Answered` certificate locates. The distinct scan (`FileSymbols`) runs inside the screen. A builder
following "distinct words" could never certify a rule. Fix (applied): `words()` gives one `TextId` per `Position`,
indexed by position; the distinct scan stays in `ScreenScratch`.

## Not blocking (fixed in the sheet unless marked)
- **A7. Cell numbering was not stated.** The tip strips the file number from Node cells and refuses a foreign one
  (`X/reader_run/packet.rs:364`). It re-interns Symbol cells beyond the file dictionary's end (`:376-386`). Now stated
  on the port: Node cells arrive as this file's `Position`; Symbol cells as `TextId`s of the `Dictionary` handed to
  `screen` (symbols decision 3: the language fills into that layer, language api.txt:106). A foreign node is
  `Facts::Unknown`.
- **A8-A10.** `path()`/`source()` were bare `&str`/`&[u8]`: now `ryo_language::SourcePath<'_>`/`ByteSlice<'_>`, as
  execute's `ScanFile` names them. `Skip` on a cut program: execute hands each carried input up empty
  (`CarriedInput.rows: None`), now said on `Verdict`. Section 7 row 21 said `Symbol`s; the run's number is `TextId`.
- **A11 (not fixed, recorded).** `prepare` covers every accepted rule of the language, where the tip prepares one
  program per admitted set (`Retained::merged`, `d6de8581df`). Per-file work is still bounded by the active pairs'
  `selected` mask (`CS/pairs.rs:198-221`). A larger witness program per language is not measured.

## Perf: every live row touching this crate, through the fixed interface
| Row | Hot path after the fix | Survives? |
|---|---|---|
| 11 | no verify call on the trait | yes |
| 12 | `column_into` fills on its first call. `rows_known`, `read_in_part` and `any_word` never fill. Before the fix, A2 forced a fill to learn partials | yes, with A2 |
| 13 (parked) | `Screens` is frozen, `Send + Sync`, with its words in `Screens::symbols()`. A worker adds only the file's words. Before the fix, A3 made each worker intern the screen's words again, or mis-skip | yes, with A3 |
| 19 | `prepare` runs once per language per lint call (lint sheet.md:259) | yes |
| 21 | the pattern-answer cache keyed by `TextId` is in `ScreenScratch`, and `any_word` keeps the early-exit scan with no copy. The glob itself needs the node's call (A4) | yes, with A4 |
| 24 | execute fills `Screens::asked_first` ∩ reads in one call before `screen` | yes |
| 28 | languages arrive as `ScreenLanguage` data | yes |
| 29 | test order fixed inside `prepare` | yes |
| 35 | the witness program is built from the one plan, shared by `PlanNodeId`. That needs the node's call and inputs | **lost until operators adds them (A4)** |
| 49 | requirements are computed in `prepare`, inside `Screens` | yes |
| certificates (rows-trace: 387 of 7,379 pairs) | `words()` per position (A6), `located` with `&Screens` (A5) | yes, with A5 and A6 |

Crossings per file after the fix: one `screen` call, one `read_in_part`, one `complete`, one `words`. Then per witness
relation: one `rows_known`, and one `column_into` per column it reads or one `any_word` per symbol domain. Per node,
`TreeRead` is called statically for `parent_of`/`children_of`, as in every tree kernel. Nothing is `dyn`. The only
per-cell work behind the contract is `any_word`'s closure, which is inlined in execute's loop, as the tip's closure is.

## Needs other sheets (not edited here)
1. **domain/operators**: `PhysicalPlan::call(PlanNodeId) -> &OperatorCall` and `PhysicalPlan::inputs(PlanNodeId) ->
   &[PlanNodeId]`. Without them `prepare` has no typed steps (A4). The alternative is for `StepSummary` to carry the
   language-free predicates the screen tests: kind and field sets, literal words, patterns.
2. **application/execute**: (a) `open` layers the worker's `Dictionary` from `Screens::symbols()`, not
   `Programs::symbols()` (A3; execute sheet.md:336). (b) It implements the new port (`column_into`, `any_word`,
   `read_in_part` with every cause) over its one fill-on-first-use cache, translating Node and Symbol cells (A7).
   (c) api.txt:94 `ScreenFilePort<S>` becomes `ScreenFilePort`. (d) It passes `&mut Dictionary` to `screen`.
3. **domain/plan / domain/programs**: the screen's cut targets are `Crossing.step: StepNumber` (plan api.txt:59), while
   the plan it compiles is numbered by `PlanNodeId`. Programs must say how a rule's cut steps map to nodes of
   `Programs::plan()`. A crossing must also carry its file-local origin steps (the tip's `Partition.domains`/`reach`,
   read by `domain_steps`, `CS/pairs.rs:406-416`); whether `Crossing.nodes` does is not shown.
4. **domain/table**: the four tree reads already listed in sheet section 9 (`kinds_present`, `decoded_of`,
   `embedded_segments`, `starts`/`ends`).
5. **inbound/lint**: builds `ScreenLanguage` with its `number`, and hands each worker `Screens::symbols()` through
   execute (2a).

## Not checked
- `pair_checks.rs:400-1160` and `pair_summary/exact.rs` line by line: whether the evaluator reads any relation outside
  the `read`, `column` and `has_rows` closures. Whether `Crossing.nodes` carries the domains (3 above).
- `any_word` against the tip's `any_symbol`: the tip pays a hash lookup per cell (`run.ids.get`) and `TextId` cells pay
  none. The direction is a gain, but it is not measured.
