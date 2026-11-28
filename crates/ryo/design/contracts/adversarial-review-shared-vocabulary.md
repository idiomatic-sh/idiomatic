# Adversarial review: shared-vocabulary.md (bead ryo-fmx3.1.13.23.4.75, 28 Nov)

Reviewer: fresh; wrote nothing here. Brief: briefs/adversarial.md, plus the prompt's task: rebuild the four tables from the
CURRENT listings, check every owner against the import directions, flag every owner that forces a forbidden import.
The output is a cross-sheet table, not a crate, so "contract viability" means: does each named owner exist, is it the
only definition, and can every user import it. "Performance" applies only through the table types (see P1).

## Method (rerunnable)
- `checks/check-types.py .`: `578 types, 0 defined twice`, and no `ryo_<crate>::Name` named without a definition.
- Scratchpad `vocab/scan.py` over all 21 `api.txt`: top-level definitions (owner), associated types, and every
  `ryo_<crate>::Name` on a live line (skipping `#` comments, "NO LONGER PUBLIC" groups and `--` note lines). For each use
  outside the owner it checks (1) the folder directions and the domain/application order (PLAN Appendix A section 2,
  as check-graph.py encodes them), and (2) that the user's `IMPORTS:` line names the owner.
- Ports in domain/application/inbound checked against their implementors (an outbound crate implementing an
  application port would be a forbidden import): `ScreenFilePort`, `PlanInputs`, `Resources` are implemented by
  execute's per-file object (application -> domain, allowed); execute's `ProjectTablesPort` by project's
  `ProjectPopulation` (project api.txt:44; execute comes before project, allowed); ryoql's `CatalogPort`/`SyntaxPort`
  inside ryoql; lint's `MemoryPort` inside lint; table's five traits by outbound/store (allowed).
- Sheet prose scanned for `ryo_<crate>::Name` defined by no listing (13 hits; all options, history or move notes).
- check-quotes.py: 1593 quotes, 0 failures. check-graph.py: 21 sheets, 0 failures. This file and the vocabulary carry
  no `@REV` quotes, so no quote was added or changed.

## Blocking (in the draft as it was; all fixed in shared-vocabulary.md)
B1. **All four tables were stale.** The draft said 6 types were "named but owned by no sheet". Today none are:
  `RelationName`, `HostedRelation` and `KindVocabularies` are on relations. `StepNumber` is on operators, not on plan as
  the draft proposed (plan api.txt:11-12). `Key` no longer exists (cache has `KeptKey` and `KeyWriter`, and no other
  listing names either). `ColumnIndex` is gone (`ColumnNumber`). The six "owned twice" are each defined once.
  The "owned once" counts were wrong too (for example `Symbol` 8: the run's number is now `ryo_symbols::TextId`, named
  by 4; `ryo_relations::Symbol` is the per-file number, named by 1). Fix: tables rebuilt from scan.py.
B2. **The draft missed the duplicates check-types cannot see.** check-types matches only `crate::Name`, so a
  top-level name reused as an associated type, or one concept defined by two listings under two names, passes it:
  - `Corpus`: `ryo_lint::Corpus { Given, Listed(Vec<FilePath>), Walked }` (lint api.txt:46-49) restates
    `ryo_corpus::CorpusListing { Listed(Vec<FilePath>), Walked }` (corpus api.txt:46-48), and lint also has the variant
    `Port::Corpus` (api.txt:152). That breaks "one definition per concept".
  - `Prepared`: `ryo_execute::Prepared<'p>` (execute api.txt:45, a scan's inputs) and `ryo_table::TablePort::Prepared`
    (table api.txt, a prepared shape that store implements as `PreparedShape`) are two concepts with one word.
  - `Column` (relations enum, `RelationsItem::Column`, and the table cursor `TableRead::Column<'c>`), `Rows` (relations
    trait vs `PlanInputs::Rows<'a>`), `Row`, `Relation`, `Tree`: listed in the clash table, each with a proposal.
  Fix: a second table under "Owned twice" and five new rows under "Names that clash".
B3. **The draft never checked import directions.** Rebuilt result: **no owner forces a forbidden import.** In detail:
  - relations api.txt:320, :322 name `ryo_language::{Bytes, NameNote}` (domain -> outbound would be forbidden). These are
    `--` notes recording that the names moved out, not signatures. Not a violation.
  - languages/api.txt names `ryo_relations::{Relation, Column}`, `ryo_table::{Count, CellKind}`,
    `ryo_store::{FileTree, KindSet}`, `ryo_symbols::Dictionary` while its `IMPORTS:` is `language`. The language listing
    re-exports all seven (`pub use`, section 4b), so this holds. Each was checked by grep.
  - Every other cross-listing use is allowed and declared in the user's IMPORTS line. The one exception is a note line
    in execute (api.txt:130, `ryo_cache::KeyWriter` as where an old trait went): a note, not a use.

## Not blocking
N1. **PLAN's edge row and check-graph.py disagree.** PLAN Appendix A section 2: edges import "`inbound`, plus the
  factories of the crates they compose". check-graph.py lets edges import every folder. The SDK listing re-exports 35
  non-inbound types: domain/ryoql 12, relations 6, language 5, plan 3, table 3, corpus 3, operators 1, programs 1,
  execute 1 (`ProviderFault`, api.txt:97). Under PLAN's wording these are forbidden; under the check they are allowed.
  Recommendation (owner decision): change the row to "inbound, the factories of what they compose, and re-exports of
  the types inbound's requests and reports name". That matches the SDK draft and today's check.
N2. `PlanUseCase::plan` (operators) against the crate `plan`: the rename to `prepare` that the first draft recorded was not
  taken. The operators listing (lines 11-19) makes "`PlanUseCase::plan`, `RunUseCase::run`" its contract, quoting the
  owner. Kept in the clash table as not settled.
N3. `StepNumber` (operators) and `StepCount` (plan) are one concept family split across two crates. The directions
  allow it (operators < plan). Recorded; not moved.
N4. 13 names that only sheet prose uses are defined by no listing (listed in the vocabulary). Each is an option, a
  history or a move note. The symbols sheet (line 459) says the lint listing still names `ryo_symbols::SymbolsUseCase`,
  but grep finds no listing that does, so that line is stale.

## Performance (P)
P1. The vocabulary moves no type, so no hot path changes. It does record the spike-driven types the table contract
  depends on: `ColumnRead` (`Copy` cursor, per-cell reads static), `TablePort::Prepared` (once per step), and the
  `Reader<'t>: Copy`. The proposed rename of `TableRead::Column<'c>` to `Cursor<'c>` is a rename only, with no cost.

## Needs other sheets (not edited here)
- inbound/lint: `Corpus` to `{ Given(Vec<CaseSource>), Disk(ryo_corpus::CorpusListing) }`, so `Listed`/`Walked` have one
  definition (B2). The SDK listing's re-export follows.
- application/execute: rename `Prepared<'p>` to `ScanInputs<'p>`, so `Prepared` names only the table's prepared shape (B2).
- domain/table: rename the associated `TableRead::Column<'c>` to `Cursor<'c>` (it is a `ColumnRead`), so `Column` stays
  the catalog's word (B2).
- domain/operators: rename the associated `PlanInputs::Rows<'a>` to `Input<'a>`, so `Rows` stays the relations trait (B2).
- domain/symbols sheet line 459: drop the stale note about lint naming `SymbolsUseCase` (N4).
- PLAN Appendix A section 2, edges row: owner decision N1.
