# Adversarial review: domain/relations (bead ryo-fmx3.1.13.23.4.54, 28 Nov)
Reviewer: fresh, wrote nothing here. Read: COMMON.md, relations sheet.md and api.txt in full, review.md, perf-gains.tsv,
table/spike.md and table/api.txt, the language listing's lines naming this crate, and every listing's `ryo_relations::`
references (all resolve to a line here). Code read at TIP 2a207464c and MAIN f4ae3bd802 only through `git show|grep`:
relations `interface.rs`, `catalog/types.rs:60-200`, `relations/service.rs:60-360`, `relations/types.rs`,
`terms/service.rs`, all 80 `item.rs` form/keys clauses; language `fillers/{service,types}.rs`, `parse/collect.rs`;
executor `reader_run/packet.rs:55-150`, `check_session/project.rs:225-300, 500-520`, `check_session.rs:1450-1475`,
`finish.rs:405-430, 585-615`, `pair_checks.rs:320-335`; values `hosted/*`, `descriptions/types.rs`; sdk
`validate/schemas.rs:120-160`. Checks before: quotes 1,510/0, types 552/0, graph 21/0.

## Blocking
**A1. `is_key` derived from `KEYS` changes what RyoQL believes is unique (api.txt:48 before; sheet 5b, decision 2).**
The draft answered `is_key` "from `FilledKey::Unique`, `KEYS`, the node-table id" and decision 2 merged "three
statements of a key" into one. `KEYS` is another concept: "the columns every language that fills it promises a fill by
key for" (`interface.rs:58-60`). Eleven keyed columns repeat: binding_read `Name`, binding_shadow `Binding`,
constant_key `Id`, expression_shape `Id`, expression_type `Id`, inherits `Occurrence`, lookup_scope `Reference`,
raw_format_segment `Id`, scope `Child` (with `Filled(Many(Parent))`), token_link `Source` and `Target`. RyoQL reads
`is_key` as `Uniqueness::Unique` (`query_language/src/domain/resolving/service.rs:47`), "so a projection that keeps it
has no repeated rows to drop": wrong answers, not a slowdown.
Fix (applied): `Key` iff `FORM == Filled(Unique(column))`, or `FORM == NodeTable` with `EXTENT == Own` and
`NODE_COLUMNS` mapping the column to `NodeColumn::Id`. Checked against all 80 items: 11 `Unique` items plus syntax_tree
`Id` and syntax_child `Child` = exactly today's 13 (`relations/service.rs:330-350`); the two `Embedded` node tables are
not keys today and stay so. Decision 2 now names two concepts with one definition each. Proof row added (sheet 6).

**A2. Twelve tree words were dropped from the public surface with no home (api.txt NO LONGER PUBLIC #4 before).**
`Flags`, `TOKEN`, `IMPLIED`, `NO_FIELD`, `KIND_LIMIT`, `Extent`, `Half`, `ExpansionId`, `ElementOrigin`,
`EmbeddedMapping`, `EmbeddedSource`, `Expanded`: no listing defines them, yet at the tip language names them
(`language/src/domain/builders/service.rs:20` imports `Extent, Flags, KindBits, Offset, Position`; `domain/words` uses
`Half`), the SDK re-exports them (`sdk/src/resources/languages.rs:301` and others), the executor uses `EmbeddedMapping`
and `Expanded`, and python, rust and typescript use `TOKEN`, `NO_FIELD`, `ExpansionId`, `EmbeddedMapping`. A builder
following the draft breaks nine crates or invents a home. Fix (applied): a "held here" group above NO LONGER PUBLIC, 12
lines tagged `[changed: adv A2]`; decision 5 keeps its pick (table's tree half or outbound/language) as the move.

**A3. The typed cells were a "no-home group until the table spike decides"; the spike recorded FAIL.** (api.txt typed
cell group; sheet 5b; decision 2.) A group with no home is a half-way state, and the decision it waited on will not come
in this form. The types cannot leave to anything above: the generated row structs and `Rows::partial_at`
(`relations/types.rs:277-287`) hold `FileId`, `NodeId`, `Integer`, `Flag`, `Name`, and execute, project, screen,
language and programs already name `ryo_relations::{FileId, NodeId, Value}` (25 lines). Fix (applied): owned here, as
today; decision 2 keeps the later move to `table` open to the owner once a table contract passes.

## Performance
**P1. `columns` allocated per call, on a per-row path (fixed).** `columns(Relation) -> Vec<Column>` builds the item's
`vec!` and collects again (`relations/service.rs:72`, `catalog/types.rs:156-157`): two allocations a call.
`Collect::rows` calls it once per project row to learn the width (`language/.../parse/collect.rs:49`), walked per
file (`executor/.../project.rs:242`) and per project (`:518`): the project path of rows 4, 7 and 23. The executor also
calls it per bound node column per file (`reader_run/packet.rs:127`, rows 24 and 39). The spike's lesson (spike.md,
F8: anything built per cell or row through a contract costs) applies directly. Fix (applied): `columns(..)` and
`RelationsItem::columns()` answer `&'static [..]`, like `kinds`. It compiles: the item macro emits a private
`&[Column]` constant beside `KEYS`, which already builds `Column::Item(..)` values in a const. Callers that index or call
`.len()`/`.iter()` are unchanged. Three callers that use `.into_iter().map(..)` add `.copied()`: executor
`finish.rs:419`, `pair_summary.rs:598` and query_language `resolving/service.rs:40`.

Live perf-gains rows traced through the drafted interface (none has code here; each depends on a declaration):
| Row | Path through this crate | Crossings | Verdict |
|---|---|---|---|
| 3 | `Rows::write(Row)` takes a whole typed row; demand by `Column` | per row, generic | survives only if the filler may skip an undemanded field and the writer drop an undemanded column (language sheet must say so) |
| 4, 7, 23 | `scope_of`/`SCOPE` at load; `columns(..).len()` per project row; `&mut dyn RowWriter` per project row | load; per row | `columns` fixed (P1); the `dyn` per project row is the language sheet's |
| 12, 24 | `fact_form`, `node_extent`, `number_of`, `kinds` per bound relation per file | per file x relation, static `match` | survives |
| 39 | `term_text` per text cell (`packet.rs:72`), `columns(..)[c]` per node column | per cell / per column | survives; concrete, allocation-free; `#[inline]` noted so it does not rely on fat LTO |
| 5, 44 | `Rows::write` then `words(row)` (`to_bits` per cell, monomorphic) | per row | survives; the language listing already removes the `dyn` per row |
| 31, 45 | relations added (`binding-resolution`, `lookup-scope`, `annotation-evaluation`) | none at run time | survives |
No measured gain is lost by the draft as fixed. The remaining run-time text lookup (`relation_named` inside `visit`,
`check_session.rs:1465`) is a call site of the executor; the operators (`OperatorCall::Base(RelationInput)`) and execute
(`&[Relation]`) listings already hand a `Relation`.

## Not blocking
**B1. A false caller claim (sheet 5b, fixed).** "`to_bits`/`from_bits` are called by language and by the python, rust
and typescript crates": at the tip `from_bits` has one outside caller, a language test fixture
(`parse/fixtures/rows.rs:10,124`), and `to_bits` none; the rust hit is a corpus fixture's text. Inside the crate,
`relation_row!` calls `to_bits` per cell (`catalog/types.rs:180`).
**B2. `[main]` lines dropped `const` (fixed).** `capability_relation`, `number_of`, `provenance_of`, `unknown_symbol`,
`owner_of` are `pub const fn` on main and the tip; the listing wrote `pub fn` under `[main]`.
**B3. Section 9 was stale (fixed).** The language listing already takes `&mut impl Rows<Row>`; the remaining `dyn` per
row is the project path only.
**B4. Two "not checked" items checked (fixed).** The `HostedColumn` fold holds: the only non-test constructor maps
`HostKind` (`sdk/.../validate/schemas.rs:141-145`). The `is_key` comparison is A1.
**B5. Viability otherwise holds.** Every `ryo_relations::` name on other listings resolves here; `Rows<Row>` and
`RowWriter` stay object-safe (no generic methods; 80 object-safe supertraits, as today); `RelationsItem` is sealed and
used only generically (associated consts make it non-object-safe, and nothing holds it as `dyn`). Every `ryo_table` name
used here (`CellKind`, `CellWord`, `Count`, `KindBits`, `Offset`, `Position`, `PropertyId`, `FieldCode`, `ByteSpan`,
`NameText`) is a plain data type on the table listing. None of them is a table trait, so the spike's failure does not
touch this crate. The import stays `relations -> table`, with no cycle.
**B6. Open, not fixed:** the path form (flat `ryo_relations::X` re-exports at the crate root against today's
`domain::...` paths) is undecided here and on every listing; PLAN should state it once.

## Needs other sheets
- **domain/table** api.txt:103 lists `ryo_relations::domain::relations::types::Value` under NO LONGER PUBLIC, while
  relations keeps it public (A3) and the language listing re-exports it (api.txt:253). Drop the line or point it at
  relations decision 2.
- **domain/table (tree half) or outbound/language**: take the 12 held tree words (A2); `NO_FIELD` becomes a
  `FieldCode` constant beside `FieldCode`. Until one does, relations holds them.
- **outbound/language** api.txt:55, 114, 117, 123: `file_rows`/`project` take `&mut dyn RowWriter`, a `dyn` call per
  project row (rows 4, 7, 23), and `Collect::rows` copies every row (`row.to_vec()`, `collect.rs:51`). Hand the
  project's rows over generically or as columns per relation.
- **outbound/language**: for row 3, say that a filler handed a `Demand` may leave an undemanded field at its default
  and that `ColumnsWriter` may drop an undemanded column.
- **domain/table**: a catalog relation's `Shape` is built once per run from `columns`, `column_name` and `kinds`
  (static data) and prepared once (`prepare`), never per file (spike H2 and F8; today `finish.rs:419` builds names per
  `Run::catalog`).
- **ledger.tsv / INDEX.md**: the tree words' rows change from "no home" to "held in relations".

## Checks after the fixes
check-quotes 1,529 quotes, 0 failures (13 new quotes in sheet.md, each also re-read with `git show | sed -n`).
check-graph 21 sheets, 0 failures. check-types 571 types: one double definition, `ColumnRead` (domain/operators and
domain/table). That is outside this sheet and was not caused by these edits.
