DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 11 (then "more types should make you move faster"): the kit `ryo_language::contract` is listed whole behind `fixtures` (api.txt), every primitive and `Option` named (about 50 named types and the 80 `<Relation>ExpectedRow`); check-plain has no test-only exception.
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): moves.tsv claims relations' `kinds/service.rs` and `service_test.rs` into `kind_index/`.
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M13 the `Dictionary` a language fills is the file's own words; the store translates on lend. Each is stated in the sheet's decision (its MOVE line) and the listing.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): add `impl Default for Elements`, `impl<Class, Word> Default for RetainedKeyIndex<Class, Word>`, `impl Default for ShapeIndex` (build 139 derives them: domain/elements/types.rs:138, keys/types.rs:160, shapes/types.rs:20) and `Trees::lossless(&mut TableBuilder, Offset) -> Lossless` on `TreesService` (build 139's public `trees::lossless`, domain/trees/service.rs:15); api.txt lines tagged.
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.152; review.md beside the sheet): A1/A3 `LanguagePort` and its answers listed under PORTS; A4/B4 the structs the nine build or read carry the tip's fields, the 14 author-library services and `ConnectionService` are made by `Default`, `Children` iterates; D2 the macros sit in the concepts' `service.rs` and the kit in `connection/fixtures/contract.rs`; D3 the root free functions become `Connection` methods, `LanguageConnection::new` and `CheckedNames::try_from`; F1 (mechanisms.md M13) the reader keeps the file's own words (`NumberedFile.fact_words`), `fixed` is place + 1 in them and `fixed_ids`/`FixedIds` go; I2 `answers/**` split so `Support`, `absent` and `declared::Manifest` have rows; I1/I4 the gate lines are commands. Each line below that changed says so.
Owner, 29 Nov, on describe: "crate? delete both." (bead ryo-fmx3.1.13.23.4.131): `LanguagePort::{relations, supports}` and their answer types go; the moves.tsv, tests.tsv and api.txt lines that say `dropped: "crate? delete both."` are the instruction, and override any count or line below that still names them.

```
BEAD: ryo-fmx3.1.13.23.5.15            WORKTREE: /workspaces/ryo-build/language   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-language
FLAGS: F11: the kit reads no environment: `routes_frozen` verifies; `record_routes` and `routes_corpus_frozen` are explicit functions (api.txt); the recorder is the tools-workspace binary `routes-record`. [changed: FLAGS 29 Nov: F11]
SHEET: build/ports/stage2/contracts/outbound/language/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 180 rows: 35 path-only, 49 signature, 65 rewritten, 5 restored-main, 26 left-behind; every tip file of
   crates/ryo/crates/language, core/src/outbound/language, sdk/src/resources/languages and sdk/src/domain/language has a row)
   2a207464c crates/ryo/crates/language/src/inbound/use_cases/{walk,project}/**  -> src/inbound/use_cases/{walk,project}/**   signature
              (walk into ryo_tree::FileTreeWriter; Fillers/FillItem with `&mut impl Rows` and `&Demand`; one WalkError with Library { reason };
               no default bodies; coverage -> Coverage; no Option)
   2a207464c .../language/src/domain/fillers/types.rs 34-194   -> src/inbound/use_cases/walk/types.rs; 195-419 -> src/inbound/use_cases/walk/service.rs
   2a207464c .../language/src/domain/{facts, fillers}/service.rs (kept parts), facts/types.rs (kept parts), parse/named.rs
                                                             -> src/domain/connection/{service.rs, types.rs}   (FactSource::fill over &mut dyn TableFill)
   2a207464c .../walk/numbered.rs                            -> src/domain/connection/numbered_walk/value.rs   rewritten (the reader's own words of each file, cleared per file and lent as `fact_words`: M13; Library errors)
   2a207464c core/src/outbound/language/** (LanguagePort, types, adapter, fake) -> src/outbound/language/** (adapters/linked, factory::linked)
   2a207464c core .../adapters/use_case/connection.rs, sdk/src/domain/language/types.rs -> src/domain/connection/{language_connection, languages}/value.rs
   2a207464c sdk/src/resources/languages.rs, languages/{contract.rs, macros/**} -> src/lib.rs (78 re-exports), src/domain/connection/fixtures/contract.rs,
              and each macro in the service.rs of its concept: link!, catalog_names, language_crate_version! in domain/connection; fills! in
              inbound/use_cases/walk; reads! and its statements in inbound/use_cases/project (no src/macros/: D2, REVIEW 29 Nov)
   2a207464c .../language/src/domain/<author modules>/**     -> src/domain/<concept>/** (interface + service; elements -> element_reads,
                                                                expansions -> expansion_marks, symbols -> symbol_table)   rewritten
   2a207464c .../inbound/use_cases/parse/fixtures/**         -> src/inbound/use_cases/walk/fixtures/kit/**   signature (the kit on the walk)
   f4ae3bd802 crates/ryo/crates/language/tests/{allocation.rs, ui/fail_parse_missing_a_relation, ui/fail_reader_writes_another_relation,
              ui/fail_builder_reaches_the_table, ui/pass_every_relation_answered}  -> tests/   restored-main (restated on the walk)
   2a207464c .../language/src/domain/answers/{types.rs 18-31, 151-183; service.rs 1-11} -> src/inbound/use_cases/project/{types.rs, service.rs}
              (`declared::Manifest`, `Support` and its private `Answer`, `absent`: the listing keeps them; I2, REVIEW 29 Nov)
   LEFT BEHIND parse use case (interface, types, use_case, errors: replaced by the walk, decision 12.1); the rest of domain/answers/** and
               domain/semantics/** (replaced readers; batch render on FactSource); domain/node_table/** (domain/tree, 12.2 made);
               facts' words engine (ryo_symbols' Dictionary: a layer over the language's base, M13) and FilledColumns (TableFill); the SPIKE fill counters; diagnostics
               types (domain/tree); executor check_session/{linked, source}.rs; main's 7 ui cases of the old reader contract;
               the orphan relation_masks.rs; application/completion.rs
2. BUILD TO api.txt (844 public lines: 598 USE CASES [changed: HANDOFF 29 Nov: recounted after SIMPLER 29 Nov / trial FIX 1 (trial-sweep.md P5)], 161 PORTS (the port, its answers and the fixtures kit `contract`, PICKS pick 11), 85 FACTORIES) [changed: RECHECK 29 Nov: A1, J3: was "682 public lines: 562 USE CASES, 38 PORTS, 82 FACTORIES; 1 listed private, `file_source`", before pick 11's kit, the PROFILING lines and the blanket `ProjectEngine` impl's removal]. The built crate's
   generated listing must equal it. WalkUseCase and ProjectUseCase by their full paths; no `impl LanguagePort for Arc<L>`;
   no Option in a public line; no NodeTable, NodeTableBuilder, FilledColumns, FactColumn, Wanted, FileWords, FixedIds anywhere public;
   no `pub fn` outside an impl but the listed ones (`absent`, `reads_manifests`, `outbound::language::factory::linked`): the connection's calls are
   `Connection` methods on `ConnectionService`, a connection is made by `LanguageConnection::new`, checked names by `CheckedNames::try_from` (D3).
3. MAY IMPORT: ryo_table, ryo_tree, ryo_symbols, ryo_relations, ryo_operators. No outbound crate (no store), no SDK.  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   Outside: the tip's language crate's outside dependencies, unchanged. Dev: a counting global allocator in tests/allocation.rs,
   trybuild for tests/compile_fail.rs, cucumber for tests/bdd.rs (as at the tip).
4. TESTS (tests.tsv, 95 rows: 27 carried, 56 restated, 12 new) [changed: RECHECK 29 Nov: I3: was "94 rows .. 11 new", before PROFILING's points row]. Walk use case 3 tests (12 rows), project 2, 11 scenarios (walk 8,
   parse's 2 restated on the walk, project 1), 4 domain service files of the contract and 16 of the author library, 8 compiler cases plus the SDK's 14 (moved with the macros, CONSIST 28 Nov item f; `fail_relation_defined_by_a_language` is domain/relations')
   (3 carried, 4 restored from main, 1 new), the allocation test (restored) and its steady-state row (new), the LanguagePort contract
   over the linked adapter and the fake (new), the conformance kit the nine run (their work order runs it per language).
5. PERF TO HOLD: perf rows 3 (Demand reaches every fill body), 4 (uses_project once, the merged answer), 5 (one numbered visit for all
   nine), 12 (fill on first use, at most once per relation per file), 24 (one provider call per file; no column allocation in steady
   state through TableFill::take), 31, 33 (one-pass tree write), 39 (the file's own words, as build 139's FileWords; the store translates a lent Symbol column once per column
   through the word cache: M13), 44, 45.
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: warm and one-edit cells at build 139 or better beyond noise (decision 12.5's measure: Django nf139 85.8 ms and 2,313.2 ms,
   NF 6.67% and 6.05%, gate-outcome.md) [changed: RECHECK 29 Nov: F4: was "68.8 ms and 2,469 ms CPU", before gate-outcome.md's FIXES 29 Nov floors]; CPU on Python, TypeScript and Rust at build 139 or better beyond noise, Tastemaker floor only (the fill path's
   share of CPU, 13% today, rides in these cells); G1 instructions in ryo_language no more than +0.2% (fastapi, dagster,
   hono, ripgrep, root); G3 allocator calls no more than +0.5%; G4/G5 no counter, fixture, `RecordingInstruments` or `profile_tools` symbol in `tm`, `vec`, `vec_ts`, `vec_rust` or the release `ryo` [changed: RECHECK 29 Nov: N54: G5's names and images]. [changed: SIMPLER 29 Nov: owner "simplify it"]
   EXPECTED IMPROVEMENTS: none of its own (gate-outcome.md).
6. TASTEMAKER: crate-language, nu-hex-language, internal-package-allowlist (allowed-packages = table, tree, symbols, relations, operators, measure;
   tm-entries.md lists table, tree, symbols, relations, operators: the measure entry is a shared change reported in recheck/outbound-language.md) [changed: RECHECK 29 Nov: E2: measure was missing, so the allowlist refused item 3's import]; the re-pointed entries of tm-entries.md section 3 that name this crate
   (collection-members with ryo_language::FillItem and ManifestItem; no-default-trait-methods; the compiler-ui template with its ui-case
   minimum at the 8 `fail_*` cases of the sheet's section 6; the allocation-test template at tests/allocation.rs).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-language --features fixtures -sss > /tmp/ryo_language.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_language /tmp/ryo_language.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-language --features fixtures       passes: the 95 rows of tests.tsv, bdd and compile_fail included; none ignored [changed: RECHECK 29 Nov: I4: was 94, the result in parentheses]
   cargo test -p idiomatic-sh-ryo-language --test allocation          passes, alone in its process [changed: RECHECK 29 Nov: I4: no expected result was stated]
   cargo tree -p idiomatic-sh-ryo-language --edges normal --depth 1 | grep 'idiomatic-sh-ryo'    prints itself, table, tree, symbols, relations, operators, measure only  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
   git grep -n -E 'ParseUseCase|NumberedVisit|NumberedFacts|FileRelations|ParseEngine|NodeTable|FilledColumns|FileWords|FixedIds|Wanted::' -- crates/ryo/crates    prints nothing
   tm check crates/ryo    passes crate-language, nu-hex-language, the allowlist, no-default-trait-methods and the re-pointed entries with no new violation
   PRICE_COMPARE_TAG=<tag> python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-line-run.py REV OUTDIR cg fastapi dagster hono ripgrep root   findings equal build 139's on all five or it stops (run by the integrator; <tag>, REV and OUTDIR are the gate's, gate-nocopy.md G1; REVIEW 29 Nov: I1/I4, was one prose line)
   for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py <tag> || exit 1; done   exits 0: CRATE ryo_language delta no more than +0.2% on each (G1)
   for p in fastapi dagster hono ripgrep root; do python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py <tag> $p || exit 1; done   exits 0: MALLOC delta no more than +0.5% on each (G3)
   for i in tm vec vec_ts vec_rust ryo; do nm --defined-only OUTDIR/$i | grep -cE 'profile_tools|RecordingInstruments|Crossings|CountingStore|CountingAllocator'; done   prints 0 five times (G4/G5) [changed: RECHECK 29 Nov: N54, I4: G5's names and the release `ryo`; the brace form printed one count for all four] [changed: SIMPLER 29 Nov: owner "simplify it"]
   bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh window bash /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-nine.sh <tag> "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=OUTDIR@REV" cold && python3 /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-table.py <tag>-new   every wall, cpu and peak cell of new at or below b139's median x (1 + that cell's NF from nf139) on Python, TypeScript and Rust [changed: RECHECK 29 Nov: N1, N2: line 5's CPU cells had no command; the store's window line]
   bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh timing python3 /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-warm.py <tag>-new OUTDIR django pandas fastapi dagster hono vite ripgrep clap check
                                                    (three repetitions; medians against build 139 re-measured in the same window: the warm and one-edit
                                                    cells of line 5 no worse beyond each cell's nf139 noise floor)
                                                    [changed: RECHECK 29 Nov: I4: the four gate scripts by absolute path; were `one-engine/..`, `codex/..`, `build/tm-int/..` on no stated base]
8. DO NOT: keep ParseUseCase or any of its twins beside the walk; give the language a tree or a column buffer of its own, or a dictionary
   beyond the reader's per-file words over its base (M13); put a dyn call per row or per node on the per-file path; add a default trait body; re-export through the SDK; import the
   store; add a public item or an Option; add a free `pub fn` (D3); drop a designed member without the successor api.txt names.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/12-language.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `factory::linked`, `NumberedWalk::new`, `LinkedProject::new` (api.txt FACTORIES; `link!` hands the kit to the last two) [changed: RECHECK 29 Nov: N49, N56: the two engine constructors of the locked spec were missing]   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_measure::InstrumentsOff` in the product and gate images)  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: `language.vocabulary` (`Vocabulary`); `language.open` (`Open`); `language.walk` (`Walk`) (per step); `language.walk.syntax` (`WalkSyntax`); `language.walk.tree` (`WalkTree`); `language.walk.model` (`WalkModel`); `language.walk.recognize` (`WalkRecognize`); `language.consume` (`Consume`) (per step); `language.token_words` (`TokenWords`) (per step); `language.notes` (`Notes`) (per step); `language.fill.<relation>` (`Fill`) (per step); `language.named` (`Named`) (per step); `language.render` (`Render`) (per step); `language.projection.<relation>` (`Projection`) (per step); `language.project` (`Project`); `language.project_entries` (`ProjectEntries`); `language.project.resolve` (`ProjectResolve`); `language.project.file_rows` (`ProjectFileRows`) (per step); `language.project.file_entries` (`ProjectFileEntries`) (per step); `language.project.context` (`ProjectContext`); `language.project.manifest` (`ProjectManifest`); `language.project.spread` (`ProjectSpread`); `language.open.layer` (`OpenLayer`); `language.walk.clear` (`WalkClear`); `language.vocabulary.freeze` (`VocabularyFreeze`); `language.vocabulary.declared_terms` (`VocabularyDeclaredTerms`); `language.vocabulary.words_of` (`VocabularyWordsOf`); `language.walk.writer` (`WalkWriter`); `language.walk.finished` (`WalkFinished`)  [changed: RECHECK 29 Nov: N50: `<relation>` closed in two names; was `language.fill.<relation`, `language.projection.<relation`]  [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them]
      OUTCOMES (each answer counted at its point through `Instruments::outcome`, domain/measure api.txt:45): `language.walk` walked / `WalkError::Library` / `WalkError::Unsupported` (api.txt:372-374); `language.fill.<relation>` `Fill::Written` / `Fill::Absent` (api.txt:170-172)  [changed: RECHECK 29 Nov: N34: the answers a walk and a fill give were not counted]
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      One token word inside that loop: none: per-element
      One row of a fill (`Rows::write` into the columns writer): none: per-row
      One projected row: none: per-element
      Port: `reads_manifest` of one path: none: per-element
      `Languages::reads` (which language reads a path): none: per-element
      Author library (14 unit services: builders, element reads, names, symbols, keys, shapes, ..): none: per-element
   SWAPPABLE PARTS: The language's walk and project (whole languages, swapped by linking another) -> already: `WalkEngine`, `ProjectEngine` through `LanguageConnection::new`, `Languages` through `factory::linked`; the blanket `impl<P: ProjectUseCase> ProjectEngine for P` is gone, so every project engine is a `LinkedProject` holding the kit [changed: RECHECK 29 Nov: N52, N56: the line was cut off; the blanket impl moved to NO LONGER PUBLIC]
   OWNS: P34 (fill elements, with languages)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public constructors (`NumberedWalk::new`, `LinkedProject::new`, `factory::linked`) with `InstrumentsOff::new()` and its `fixtures`: `walk/visit`, `fill/<relation>` and `render` of the fixture language, `project/resolve` and `project/file_rows` of its project, and `port/{project, project_entries, reads_manifest, kind_vocabularies}` over `factory::linked`, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent; the author library's unit services are per element and run inside `walk/visit`  [changed: RECHECK 29 Nov: N36: every public use case and port method named; was "walk and fill of the fixture language"] [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE:
      `language.walk`, `language.consume`, `language.token_words`, `language.notes` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff (and on hono and ripgrep for the typescript and rust walks). [changed: SIMPLER 29 Nov: owner "simplify it"]
      `language.fill.<relation>` (per relation per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; the fill share of CPU (13% today) no worse. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `language.projection.<relation>`, `language.named`, `language.render` (per relation or batch per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `language.project.file_rows`, `language.project.file_entries` (per project file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator) [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN:
   cargo bench -p idiomatic-sh-ryo-language --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_language --by-crate --observers all --out /tmp/ryo_language-profile   exits 0 and writes /tmp/ryo_language-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/language && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_language-profile --crate ryo_language   prints nothing

DECIDED: DECISIONS.md 12.8, accepted 29 Nov (owner: accept all picks for now): the nine import this crate alone, through the 78 re-exports
DECIDED: DECISIONS.md 12.9, accepted 29 Nov (owner: accept all picks for now): walk_file, buffers, project_structure replaced by open then visit
Not blocking: 12.1, 12.2, 12.3, 12.4 (sheet decision 5), 12.5 made 28 Nov; 12.6 no longer asked.
```
