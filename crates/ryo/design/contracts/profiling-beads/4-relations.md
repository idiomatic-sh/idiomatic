# ryo-fmx3.1.13.23.4.166.4: domain/relations

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: The relation catalog: what each relation declares, down to the words and typed cells its rows are written in.
INJECTED TODAY: none. Four unit services, each `Clone + Copy + Default` with no `new` and no field: `pub struct ryo_relations::catalog::service::CatalogService` (api.txt:454), `pub struct ryo_relations::description::service::DescriptionService` (:459), `pub struct ryo_relations::terms::service::TermsService` (:464), `pub struct ryo_relations::cells::service::CellsService` (:469). Callers hold `R: Catalog` (and the others) as type parameters.

Decision for the crate: **takes no `I: Instruments`.** The catalog is pure data and compile-time code: every method answers one element of the closed catalog (a relation, a column, a cell kind, a term, a cell) with one `match` arm, a shift or a static slice, so the call is a few instructions that inline into the caller (B rule 4: no point on a per-element, per-row or per-cell call). The two calls that walk a list (`declared_terms`, `words_of`) run once per run or per word block, inside a caller that holds the kit, and a point at that call site measures exactly that span. A kit held by a `Copy + Default` unit service that never calls it is a hollow field. Below the callers' points `ryo_relations` is measured out of process by crate (Callgrind `CRATE ryo_relations`).

## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `Catalog::name`, `columns`, `kind`, `kinds` (per relation or column, generated per item) | crates/ryo/crates/relations/src/domain/relations/service.rs:52 | element (one relation or column a call; callers ask per step at prep, per column, and `kind` per cell in a decode) | none: per-element | `catalog/interface.rs` `Catalog` | - | L28 |
| `Catalog::all`, `relation_named`, `column_named` (lookup by name) | crates/ryo/crates/relations/src/domain/relations/service.rs:185 | element (one name a call, at load per rule reference) | none: per-element | `Catalog` | - | L28 |
| `Catalog::is_key`, `number_of`, `relation_of`, `host_cell_kind`, `kind_column` | crates/ryo/crates/relations/src/domain/relations/service.rs:330 | element | none: per-element | `Catalog` | - | - |
| `Catalog::scope_of`, `fact_form`, `key_columns` | crates/ryo/crates/relations/src/domain/catalog/service.rs:185 | element (one relation a call) | none: per-element | `Catalog` | - | L28 |
| `Catalog::effective_extent`, `covers_own_tree_for` | crates/ryo/crates/relations/src/domain/catalog/service.rs:332 | element | none: per-element | `Catalog` | - | - |
| `Description::class_of`, `folder_of`, `promise_of`, `provenance_of`, `is_declaring`, `kind_name` | crates/ryo/crates/relations/src/domain/relations/service.rs:122 | element (one relation a call; the screen's `class_of` per pair it screens) | none: per-element | `description/interface.rs` `Description` | - | L22 |
| `Description::vocabulary_of` | crates/ryo/crates/relations/src/domain/relations/service.rs:300 | element (one column a call) | none: per-element | `Description` | - | - |
| `Description::needs_notes`, `capability_relation` | crates/ryo/crates/relations/src/domain/catalog/service.rs:298 | element (one relation a call; project per relation it fills) | none: per-element | `Description` | - | - |
| `Terms::is_term`, `symbol_meaning` (a Symbol cell's meaning) | crates/ryo/crates/relations/src/domain/terms/service.rs:133 | cell | none: per-cell | `terms/interface.rs` `Terms` | - | - |
| `Terms::term_symbol`, `unknown_symbol`, `owner_of`, `reason_name` | crates/ryo/crates/relations/src/domain/terms/service.rs:67 | element (one term a call) | none: per-element | `Terms` | - | - |
| `Terms::declared_terms` (every declared term, iterated) | crates/ryo/crates/relations/src/domain/terms/service.rs:109 | once per run (each term then interned per token) | point | at the caller: execute's declare-words point and outbound/language's base point (their beads); rows out = terms declared | out: terms | - |
| `Terms::words_of` (one block's words as a `Vec`) | crates/ryo/crates/relations/src/domain/terms/service.rs:93 | word block (at load) | point | at the caller: the load or base point that reads the block (programs, outbound/language; their beads) | out: words | - |
| `Cells::to_bits`, `from_bits` (a typed cell to its word and back) | crates/ryo/crates/relations/src/domain/relations/service.rs:253 | cell | none: per-cell | `cells/interface.rs` `Cells` | - | - |
| `Cells::node_id`, `node_file`, `node_position`, `diagnostic_id` | crates/ryo/crates/relations/src/domain/relations/service.rs:215 | cell | none: per-cell | `Cells` | - | - |
| `Cells::location` | crates/ryo/crates/relations/src/domain/relations/service.rs:289 | cell | none: per-cell | `Cells` | - | - |
| `RowWriter` / `Rows<Row>` (the typed row sink a language writes) | crates/ryo/crates/relations/src/domain/relations/types.rs:277 | row | none: per-row | `row_writer/interface.rs` `RowWriter`, `Rows<Row>` (implemented by the languages) | - | L27 |
| `RelationsItem` (one catalog item per relation, sealed) | crates/ryo/crates/relations/src/domain/relations/collections/relations/analyzed_source/item.rs:1 | element | none: per-element | `catalog/collections/relations/interface.rs` `RelationsItem` | - | L28 |
| `Term` (the handle of `Terms`) | crates/ryo/crates/relations/src/domain/terms/types.rs:53 | element | none: per-element | `terms/interface.rs` `Term` | - | - |
| swap the catalog | crates/ryo/crates/relations/src/domain/catalog/service.rs:1 | element | none: per-element | no second catalog: one definition per concept (levers.md L28: a new relation is an additive catalog item, not a swapped catalog); callers stay generic over `R: Catalog` for tests | - | L28 |

No-point lines for the sheet (rule 4): every `Catalog`, `Description`, `Term` and `RelationsItem` call answers one catalog element; every `Cells` call and `Terms::is_term`/`symbol_meaning` is per cell; `RowWriter`/`Rows` is per row. No point inside any of them.

## Constructors after
none: no constructor changes. The four unit services keep `Clone + Copy + Default` and gain no field.

## Traits added
none. `Catalog`, `Description`, `Terms`, `Cells`, `RelationsItem`, `Term`, `RowWriter`, `Rows<Row>` keep every line.

## Composition (the edge)
Nothing of this crate is composed with a kit: `CatalogService::default()` and the other three are made where they are held, as today. The holders' kit: `ryo_measure::Kit::all_off()` in the product and gate images, `Kit::all_off().with_clock(clock).with_allocations(allocations).with_counts(counts)` (tools from `tools/profile_tools`) in the `*_metered` images.

## Points (the crate's point type, api.txt form)
none: no `RelationsPoint`.

## Landing-gate lines
none of its own (no seam is added to this crate).

## Removed profiling code
- profiling.md:416 (section 6.2, row `domain/relations`): METERED `Catalog`, `Description`, `Terms` (`#[ryo_measure::metered]`, generated `Metered<T, M>` impl lines on api.txt, `metered_*_reports_every_method` rows); UNMETERED `Cells`, `RowWriter`, `Rows` (PerRow), `RelationsItem`, `Term` (PerElement); BENCH one bench per method of the three. Gone under B: no attribute, no wrapper impl line, no `ryo_measure` import, no meter test row.
- profiling.md:447 (decision O7, "in-process spans on .. relations' catalog") and profiling.md:480-482 (section 9's open METERED/UNMETERED split of `Description`, `Terms`): settled here: no point in the catalog; its two list-walking calls are measured at their callers.
- The crate's own pages carry no profiling item (grep of summary.md, sheet.md, api.txt, brief.md, moves.tsv for `metered|ryo_measure|Profile|ledger`: no hit). tests.tsv `columns_answer_a_static_slice` counts allocations "over all 78" with a counting allocator: if it is a crate-local counter it conflicts with `no-local-timing`; it counts through the one counter in `tools/profile_tools` as a test binary's dev-dependency (bead .1's pick).

## Done when
- `git grep -n -E 'Instruments|ryo_measure|Instant::now|cpu_time|tracing::' -- crates/ryo/crates/domain/idiomatic-sh-ryo-relations`   prints nothing
- `cargo tree -p idiomatic-sh-ryo-relations -e normal --depth 1`   lists idiomatic-sh-ryo-table, idiomatic-sh-ryo-tree, strum only (unchanged; no `profile_tools`, no `ryo_measure`)
- `cargo public-api -p idiomatic-sh-ryo-relations -sss > /tmp/ryo_relations.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_relations /tmp/ryo_relations.api`   prints nothing (no line added by this bead)
- `(cd crates/ryo && tm check)` with the tree-built tm: no finding under `crates/domain/idiomatic-sh-ryo-relations` from the rules that hold this crate: `no-local-timing` (the allocation test's counter included), `instruments-composed-at-edge` (no `profile_tools` in `[dependencies]`), `service-takes-instruments` (holds: the four services are units with `Default` and no `new`)
- the callers' bead files name a point at `declared_terms` and `words_of`
- gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and release `ryo`

## Not checked
- Whether the owner reads `service-takes-instruments` as requiring a kit even in a field-less unit service with no `new` (`CatalogService` and the other three); this file says no.
- Which counting allocator `columns_answer_a_static_slice` names (the sheet's test row was read, not its source).
- How often each caller asks `Catalog::kind` per cell (classed from the callers' shape, not traced).
