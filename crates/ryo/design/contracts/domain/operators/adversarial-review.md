# Adversarial review: domain/operators (bead ryo-fmx3.1.13.23.4.55, 28 Nov 2026)
Reviewer: a fresh agent; wrote nothing here. Read: COMMON.md, this sheet and api.txt in full, review.md, perf-gains.tsv,
table spike.md, the table and symbols listings, and every caller line naming `ryo_operators` (execute, project,
screen, plan, programs, language, describe, ryoql, validate, sdk, cli). Code read at MAIN f4ae3bd802 and TIP 2a207464c.
The table listing was revised by its own adversarial reviewer while this ran (D1 `ColumnRead`, D2 `Prepared`, readers
`Copy` and borrowing the table, `Table: Clone`, `distinct`); the fixes below are worded against that revision.
Checks after the fixes: quotes 1,529 / 0; types 572 / 0 twice, 0 undefined; graph 21 / 0.

## Blocking (each fixed in sheet.md and api.txt; changed lines say "(ADV)" / "ADV 28 Nov")
**A1. The store goes into `FileBuffers` and nothing gets it out.** api.txt `FileBuffers::new(S)` was the only call
naming the store, but execute's `ScanScratch::store(&mut self) -> &mut S` and `ScanUseCase::close(..) -> S`
(execute api.txt) need it, for host tables, located answer tables and returning the store to its worker (row 37).
Fix: `FileBuffers::store(&mut self) -> &mut S` and `FileBuffers::into_store(self) -> S`.

**A2. Fill on first use cannot be built behind `facts(&self, relation, &Demand)`.** A lazy fill through `&self` needs
interior mutability over the language file and over the worker's dictionary, which `Resources::symbols(&mut self)`
lends to kernels in the same `run`: a `RefCell` on the per-row interning path, or a re-entrancy panic. The language's
fill already takes `&mut ryo_symbols::Dictionary` (language api.txt:106), which an associated `type Symbols:
InternUseCase` cannot hand over. Fix: `PlanInputs::fill(&mut self, RelationInput, &Demand, &mut Dictionary)`, called by
`run` at most once per relation per file before the first kernel reading it; `facts(&self, RelationInput)` reads; `run`
takes `&mut impl PlanInputs`; `Resources::symbols() -> &mut Dictionary` (the symbols traits are sealed, `Dictionary` the
one interning implementor, so the associated type bought nothing).

**A3. "A producer is made when a kernel first reads it" did not borrow-check.** sheet 5b copied the tip's in-kernel
pulls (`self.eval` inside kernels, `Exec::probe` finish.rs:1785, `Exec::lazy` :1957), which work only because the tip's
tables are `Rc`. With `FileBuffers<S>` owning store and tables and the first table listing's `read(&'t self, ..)`, a
kernel holding a reader cannot make a producer; a lent fact's reader borrows `&inputs` while a fill needs `&mut`.
A builder would have had to invent the protocol. Fix (5b): `run` makes a node's producers depth first and fills its
relations before the kernel, gate input first and the `Gate` re-checked after each (so row 38's early stop holds);
keyed reads are indexes over made inputs; a closure's made form is its adjacency. The table revision (reader borrows
the table, `Table: Clone`) would allow node pulls inside kernels again, never relation fills; one rule covers both.

**A4. `plan` cannot compute `PhysicalPlan::shape` (nor `CatalogUseCase::shape` of `Base`).** Decision 5 removed the
catalog, and `LogicalProgram` carried only `RelationInput(u32)`: no columns for relations, frontier, observation or
host inputs. Main read them from `ryo_relations`. Fix: `LogicalProgram::input(&mut self, PlanInput<'p>, Shape)`
declares each non-node input's shape; `CatalogUseCase::shape` takes every input's shape, `Base`'s one input being its
relation; `RelationInput` is the place in the relation list plan writes beside the program.

**A5. The spike's three measured costs were open on this surface.** `facts` and `rows` return a reader by value and
nothing said "once per run" (F8: a reader per cell, about 28 Ir each, +0.9 B on dagster); kernels and expression
evaluation read by `TableRead::cell` with nothing barring a sort comparator (dedup, +0.17 B); every output table was
`write(plan.shape(node))`, a name-and-kind copy per write (spike A: +1.2 B over 755,324 writes). Fix (5c, api.txt
crate-internal note): readers once per input per kernel run; column cursor (D1) or `column_into`, dedup through the
store's `distinct`; `S::Prepared` per node made once per worker in `FileBuffers`, `write(&Prepared, RowCount)`.
`KernelRun` is generic over `S, I, R` (a `dyn` reader: about +0.7%, the spike's planted bug).

**A6. Row 21's screen half and main's designed `RowFailure` were dropped.** `StepSummary { gate, columns }` had no
field for "the bound predicate is visible to the screen as a typed test" (row 21), yet section 7 claimed it; main's
operator contract paired `PresenceMask` with `RowFailure` (`execution_domain/.../presence/types.rs:12, 41`), and the
screen sheet's decision 1(c) asks for both. Fix: `StepSummary { gate, fails: RowFailure, columns, tests: [StepTest] }`;
`Gate` takes main's meaning (`AllOf`/`AnyOf`/`Always`, the first draft's `Never` renamed).

## Not blocking (fixed)
- `CompareUseCase::holds(f, left, right)` would recompile a regex per kind word; the tip compiles once per word
  (kind_check/service.rs:117). Now `bind(Function, TextBytes) -> BoundComparison` and `BoundComparison::holds`.
- Release "after the last reader": the plan cannot know it, since which rules run in a file is the screen's per-file
  answer (main had the caller say so: `FileBuffers::used`/`unread`, file_buffers/value.rs:241, 270). Now: nodes stay until
  `ended()`, as the tip's `File::memo`; row 47 stays room. `ended()` keeps constant nodes, bound-test answer pages
  (keyed by `TextId`; the worker's dictionary is not cleared per file, execute sheet 5) and the prepared shapes.
- `NodeRows::Empty`: a node that answered nothing makes no table (the tip's shared `empty_rc`, finish.rs:1937; row 38).
- `NodeRows<'b, S: TablePort + 'b>` (the GAT `Reader<'t>` needs `Self: 't`); "not object-safe" stated for both use
  cases (every holder is already generic: execute `R: RunUseCase`, programs `O: PlanUseCase`).
- `Demand::Key` limited to a plan constant; `fill` is never per key (row 36; the tip's executor never builds
  `Wanted::Key`).
- 5b and section 7 row 36 contradicted each other ("keyed reads stay" against "no keyed evaluation"); reconciled.
- Name collision found by check-types after the table revision: operators' expression `ColumnRead` (tip
  `finish_plans::expressions`) renamed `ColumnReference`; the table's `ColumnRead` is the D1 cursor.

## Owner question (added as sheet decision 6)
- `PlanInputs::roots`/`Candidates` [main]: reachable from no `PlanInput` and no operator; `PlanInput::Tree` with
  `TreeRead::ids_of_kind` gives the same nodes. Recommend replaced-by; kept and marked until the owner rules (a designed
  contract is not dropped without asking).

## Perf rows traced through the fixed interface
| Row | Survives? | How (crossings) |
|---|---|---|
| 16 | yes | a condition per select source, bound in `prepare`; 0 crossings per row |
| 21 | yes after A6 | bound once in `plan`; pages per worker survive `ended()`; screen reads `StepSummary::tests` |
| 22 | at risk (store) | one lent reader per input per kernel run; the store's lent column cache and index must live with the filled table, not in `WorkerReader`, or rebuilding readers per run loses it |
| 30, 32, 43 | yes | `Prepared` per node in `plan`; joins and row-id lists read lent readers in place (`matching`, cursor) |
| 36 | yes | made whole once per file; keyed read is an index over a made input; nothing keyed crosses `run`/`fill` |
| 37 | yes after A1, A5 | store in `FileBuffers`, released on its worker, given back by `into_store`; prepared shapes |
| 38, 41 | yes | `Gate` in `PhysicalPlan`, checked before set-up, gate input first; `Empty` makes no table |
| 42 | yes | `Prepared` per node; counters only under `profile` |
| 12 | yes after A2 | `fill` once per relation per file on first use, with the plan's demand |
| 13 | room kept | `PhysicalPlan: Send + Sync`, constants interned before freezing |
| 20, 25 | yes | one node per equal step, memo per file; typed `LogicalProgram` in process |
| 34, 47 | lost | nothing to carry; 47 stays room (release at `ended()`) |

## Needs other sheets (not edited here)
- **domain/plan**: write the relation list `RelationInput` indexes (number -> catalog `Relation`) and call
  `LogicalProgram::input` with each non-node input's shape; the kind check uses `CompareUseCase::bind` and
  `BoundComparison::holds` (plan api.txt:27, 30 prose).
- **domain/programs**: expose the `RelationInput` -> `Relation` map to execute (`FilledRead` names `Relation`).
- **application/execute**: its private `PlanInputs` implements `fill` (the per-file fill-on-first-use cache moves from
  `facts` to `fill`); `ScanScratch::store` and `close` go through `FileBuffers::store`/`into_store`; it keeps the
  dictionary in its `Resources` and passes it to `fill`.
- **application/project**: `PhaseInputs::fill` is a no-op; its `roots` impl goes if decision 6 is taken.
- **application/screen**: name `PhysicalPlan::summary` and `StepSummary` as its decision 1(c) "Screening" (its listing
  names neither); say whether main's `AbsenceMask` is needed beside `Gate` and `RowFailure`.
- **outbound/store**: the lent column cache and per-column index (`WorkerReader`, store api.txt:40) must live with the
  filled table per file version, since readers are now made once per kernel run and are `Copy`.
- **domain/table**: none left; its revision took D1, D2 and F8. Variant C must measure them.

## Not checked
- Whether making producers before the kernel loses any tip early stop outside a `Gate` (select_kernel.rs band and keyed
  paths not read in full). `StepTest` is drafted from row 21's wording, not from `pair_summary/patterns.rs`.
- No measurement of any fix; the table contract itself is still UNPROVEN.
