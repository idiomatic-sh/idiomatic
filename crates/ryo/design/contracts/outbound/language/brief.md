DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M13 the `Dictionary` a language fills is the file's own words; the store translates on lend. Each is stated in the sheet's decision (its MOVE line) and the listing.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): add `impl Default for Elements`, `impl<Class, Word> Default for RetainedKeyIndex<Class, Word>`, `impl Default for ShapeIndex` (build 139 derives them: domain/elements/types.rs:138, keys/types.rs:160, shapes/types.rs:20) and `Trees::lossless(&mut TableBuilder, Offset) -> Lossless` on `TreesService` (build 139's public `trees::lossless`, domain/trees/service.rs:15); api.txt lines tagged.
Owner, 29 Nov, on describe: "crate? delete both." (bead ryo-fmx3.1.13.23.4.131): `LanguagePort::{relations, supports}` and their answer types go; the moves.tsv, tests.tsv and api.txt lines that say `dropped: "crate? delete both."` are the instruction, and override any count or line below that still names them.

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-language
SHEET: build/ports/stage2/contracts/outbound/language/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 169 rows: 37 path-only, 46 signature, 58 rewritten, 5 restored-main, 23 left-behind; every tip file of
   crates/ryo/crates/language, core/src/outbound/language, sdk/src/resources/languages and sdk/src/domain/language has a row)
   2a207464c crates/ryo/crates/language/src/inbound/use_cases/{walk,project}/**  -> src/inbound/use_cases/{walk,project}/**   signature
              (walk into ryo_tree::FileTreeWriter; Fillers/FillItem with `&mut impl Rows` and `&Demand`; one WalkError with Library { reason };
               no default bodies; coverage -> Coverage; no Option)
   2a207464c .../language/src/domain/fillers/types.rs 34-194   -> src/inbound/use_cases/walk/types.rs; 195-419 -> src/macros/fills.rs
   2a207464c .../language/src/domain/{facts, fillers}/service.rs (kept parts), facts/types.rs (kept parts), parse/named.rs
                                                             -> src/domain/connection/{service.rs, types.rs}   (FactSource::fill over &mut dyn TableFill)
   2a207464c .../walk/numbered.rs                            -> src/domain/connection/numbered_walk/value.rs   rewritten (no clear_words, Library errors)
   2a207464c core/src/outbound/language/** (LanguagePort, types, adapter, fake) -> src/outbound/language/** (adapters/linked, factory::linked)
   2a207464c core .../adapters/use_case/connection.rs, sdk/src/domain/language/types.rs -> src/domain/connection/{language_connection, languages}/value.rs
   2a207464c sdk/src/resources/languages.rs, languages/{contract.rs, macros/**} -> src/lib.rs (78 re-exports), src/contract.rs, src/macros/**
   2a207464c .../language/src/domain/<author modules>/**     -> src/domain/<concept>/** (interface + service; elements -> element_reads,
                                                                expansions -> expansion_marks, symbols -> symbol_table)   rewritten
   2a207464c .../inbound/use_cases/parse/fixtures/**         -> src/inbound/use_cases/walk/fixtures/kit/**   signature (the kit on the walk)
   f4ae3bd802 crates/ryo/crates/language/tests/{allocation.rs, ui/fail_parse_missing_a_relation, ui/fail_reader_writes_another_relation,
              ui/fail_builder_reaches_the_table, ui/pass_every_relation_answered}  -> tests/   restored-main (restated on the walk)
   LEFT BEHIND parse use case (interface, types, use_case, errors: replaced by the walk, decision 12.1); domain/answers/** and
               domain/semantics/** (replaced readers; batch render on FactSource); domain/node_table/** (domain/tree, 12.2 made);
               facts' words (ryo_symbols, DECISIONS.md 3.3 made) and FilledColumns (TableFill); the SPIKE fill counters; diagnostics
               types (domain/tree); executor check_session/{linked, source}.rs; main's 7 ui cases of the old reader contract;
               the orphan relation_masks.rs; application/completion.rs
2. BUILD TO api.txt (626 public lines: 586 USE CASES, 21 PORTS, 19 FACTORIES; 1 listed private, `file_source`). The built crate's
   generated listing must equal it. WalkUseCase and ProjectUseCase by their full paths; no `impl LanguagePort for Arc<L>`;
   no Option in a public line; no NodeTable, NodeTableBuilder, FilledColumns, FactColumn, Wanted, FileWords anywhere public.
3. MAY IMPORT: ryo_table, ryo_tree, ryo_symbols, ryo_relations, ryo_operators. No outbound crate (no store), no SDK.
   Outside: the tip's language crate's outside dependencies, unchanged. Dev: a counting global allocator in tests/allocation.rs,
   trybuild for tests/compile_fail.rs, cucumber for tests/bdd.rs (as at the tip).
4. TESTS (tests.tsv, 72 rows: 26 carried, 37 restated, 9 new). Walk use case 3 tests (12 rows), project 2, 11 scenarios (walk 8,
   parse's 2 restated on the walk, project 1), 4 domain service files of the contract and 16 of the author library, 8 compiler cases plus the SDK's 14 (moved with the macros, CONSIST 28 Nov item f; `fail_relation_defined_by_a_language` is domain/relations')
   (3 carried, 4 restored from main, 1 new), the allocation test (restored) and its steady-state row (new), the LanguagePort contract
   over the linked adapter and the fake (new), the conformance kit the nine run (their work order runs it per language).
5. PERF TO HOLD: perf rows 3 (Demand reaches every fill body), 4 (uses_project once, Python's answer), 5 (one numbered visit for all
   nine), 12 (fill on first use, at most once per relation per file), 24 (one provider call per file; no column allocation in steady
   state through TableFill::take), 31, 33 (one-pass tree write), 39 (one Dictionary, FixedIds: no per-file word translation), 44, 45.
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: warm and one-edit cells at build 139 or better beyond noise (decision 12.5's measure: Django 68.8 ms and 2,469 ms
   CPU at build 139); CPU on Python, TypeScript and Rust at build 139 or better beyond noise, Tastemaker floor only (symbols'
   DECISIONS.md 3.3 bar, which the fill path carries); G1 instructions in ryo_language no more than +0.2% (fastapi, dagster,
   hono, ripgrep, root); G3 allocator calls no more than +0.5%; G4 no counter or fixture symbol in a release image.
   EXPECTED IMPROVEMENTS: none of its own (gate-outcome.md).
6. TASTEMAKER: crate-language, nu-hex-language, internal-package-allowlist (allowed-packages = table, tree, symbols, relations, operators:
   tm-entries.md lists table, tree, symbols, relations, operators); the re-pointed entries of tm-entries.md section 3 that name this crate
   (collection-members with ryo_language::FillItem and ManifestItem; no-default-trait-methods; the compiler-ui template with its ui-case
   minimum at the 7 cases restored here; the allocation-test template at tests/allocation.rs).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-language --features fixtures -sss > /tmp/ryo_language.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_language /tmp/ryo_language.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-language --features fixtures       (the 58 test rows of tests.tsv pass, bdd and compile_fail included; none ignored)
   cargo test -p idiomatic-sh-ryo-language --test allocation          (alone in its process)
   cargo tree -p idiomatic-sh-ryo-language --edges normal --depth 1 | grep 'idiomatic-sh-ryo'    prints itself, table, tree, symbols, relations, operators only
   git grep -n -E 'ParseUseCase|NumberedVisit|NumberedFacts|FileRelations|ParseEngine|NodeTable|FilledColumns|FileWords|Wanted::' -- crates/ryo/crates    prints nothing
   tm check crates/ryo    passes crate-language, nu-hex-language, the allowlist, no-default-trait-methods and the re-pointed entries with no new violation
   gate-nocopy.md G1, G3, G4 lines for ryo_language print PASS; window-warm.py Django warm and one-edit within line 5's cells
8. DO NOT: keep ParseUseCase or any of its twins beside the walk; give the language a tree, a dictionary or a column buffer of its
   own; put a dyn call per row or per node on the per-file path; add a default trait body; re-export through the SDK; import the
   store; add a public item or an Option; drop a designed member without the successor api.txt names.

DECIDED: DECISIONS.md 12.8, accepted 29 Nov (owner: accept all picks for now): the nine import this crate alone, through the 78 re-exports
DECIDED: DECISIONS.md 12.9, accepted 29 Nov (owner: accept all picks for now): walk_file, buffers, project_structure replaced by open then visit
Not blocking: 12.1, 12.2, 12.3, 12.4 (sheet decision 5), 12.5 made 28 Nov; 12.6 no longer asked.
```
