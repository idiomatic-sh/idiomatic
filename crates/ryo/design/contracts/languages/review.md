# languages: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.161)

Brief: `briefs/rereview.md`. One sheet for the nine language crates (python, typescript, rust, go, html, css, markdown,
json, toml). Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md, checks/review-prechecks.md, dataflow.md, leaks.md
(item 1), gate-outcome.md, stub-compile.md, tm-entries.md, tm-violations.md, the language spec 0.5.0 and contract spec
0.8.0 in tm-assets, and this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv, tests.tsv. Code read at
2a207464c (build 139), f4ae3bd802 (main) and f0219b3b3 (build 133) in /workspaces/idiomatic-public-benchmark.

Scripts: run on a scratch copy of the contracts folder (several of them rewrite shared files: coverage.tsv,
tests-coverage.tsv, dataflow.{dot,mmd}, DECISIONS.md), before and after the revision. Not run, as the brief says:
checks/stub-workspace.py and cargo. A4, A5, B4, I5 and K3 are judged from stub-compile.md's last result (29 Nov re-run:
21 listings, 29 crates, cold check with `-D warnings`, 0 errors, 0 warnings) and from reading. This revision changes
listing lines (python's settings paths, two `fixtures::contracts` modules, four private fixture modules), so the
reconcile pass's stub compile and probe must re-run over them.

| Script | Before (this crate) | After |
|---|---|---|
| check-plain | 0 | 0 |
| check-types | 0 (2 failures, both other crates') | 0 |
| check-quotes | 0 | 0 |
| check-graph | 0 | 0 |
| check-di | 0 | 0 |
| check-files | 40 (`languages/moves.tsv`: walk fillers.rs x9, source_location.rs x3, model_fills.rs, named/imports.rs, tape.rs, python's 11 module files of husks, adapter traversals walk.rs/walker.rs/embedded.rs/output.rs x10, go walked/{fact_notes,names,signatures,syntax}.rs, typescript syntax/reading.rs) | 0 |
| check-workorders | 2 (brief.md:67, :69) | 0 |
| coverage | 0 (1 failure, other crates') | 0 |
| tests-coverage | 0 | 0 |
| leaks | 0 (2, domain/relations' brief) | 0 |
| dataflow | 0 | 0 |
| decisions | 0 | 0 |
| check-ledger | 0 | 0 |

## The checks

| Check | Before | Fix | After |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS: api.txt:35, :38, :41, :110 | none | PASS |
| A2 use cases one trait one method; only reachable types public | PASS: USE CASES none (api.txt:36); every public line is a factory or a type its signature reaches | none | PASS |
| A3 ports declared by the user | PASS: PORTS none (api.txt:39); the nine implement `WalkUseCase`/`ProjectUseCase`, declared by outbound/language, the shared crate the sheet names (5b) | none | PASS |
| A4 implementers' needs public | PASS by stub-compile.md (0 errors; the nine build as crates); the crate offers no port to implement | none | PASS (stub re-run owed by reconcile for the changed lines) |
| A5 everything else private, with a reason | FAIL: `ryo_python::fixtures::{configuration, grown, table_laws, walking}` are `pub mod` at the tip (fixtures.rs) and on no line, so the generated listing would show four unlisted public modules | api.txt:118-121 list them `-- SURFACE private: a module of private items only` | PASS |
| A6 one factory per adapter, only edges call | PASS: `linked()` per crate (api.txt:42-65), called by the command line, the SDK's tests, benchmarks and Tastemaker (sheet section 3) | none | PASS |
| A7 built API equals api.txt | FAIL: `pub mod contracts;` in python's and rust's fixtures.rs (main and tip) has no line; `cargo public-api` lists both modules | api.txt:97, :103 | PASS (DONE WHEN line 1 holds it) |
| B1 no Option | PASS (check-plain) | none | PASS |
| B2 no bare primitives | PASS (check-plain) | none | PASS |
| B3 one definition per concept | PASS (check-types) | none | PASS |
| B4 enums list variants, structs fields | PASS: stub-compile.md row 17 and 5w; `PythonTargetVersion` lists ten variants (api.txt:56-65) | none | PASS |
| B5 no layout word | PASS: public lines name `LanguageConnection`, python's settings and the two contracts; the `Vec<Vec<Seen>>` and `Keys(pub Vec<..>)` are private fixtures | none | PASS |
| C1 long-lived dependencies through `new` | PASS: each language's ports go into its walk and project contract once, in `linked()` (`link!`), as at the tip | none | PASS |
| C2 no store across a method | PASS (check-di) | none | PASS |
| C3 methods take only what they act on | PASS: the methods are the language contract's (outbound/language) | none | PASS |
| C4 generics, one Env past three | PASS: `<Language>Walk<P>` holds its ports as one parameter (form A), unchanged | none | PASS |
| C5 `dyn` only once per call or file | PASS for the contract (one `&mut dyn TableFill` per column, `Arc<dyn ..Port>` per run); the per-node `&mut dyn Output` inside go, rust and typescript adapters is build 139's crate-internal mechanism, not a domain interface, and changing it is a later perf iteration (mechanisms.md rule; sheet 7) | none | PASS |
| C6 only edges name concrete types | PASS: no Ryo crate but the edges names a language crate (sheet 5) | none | PASS |
| C7 fixture in a few lines; a test through fakes | PASS: tests.tsv carries the syntax ports' `fixtures/fake_test.rs` rows and the conformance through `fixtures::expected()` | none | PASS |
| D1 crate spec | PASS: `idiomatic.ryo/language@0.5.0` (tm-entries.md:201), the checklist's spec for languages | none | PASS |
| D2 destination files named by primitive | FAIL: the 40 check-files lines above; 25 more hidden under directory globs (go walked/{assignments, constraints, definitions, fields, modules, roles, scopes, siblings, slots, specs}.rs, python adapter {annotation, declaration, future, lexical, options, scopes}.rs, its three grammar.rs, rust file_view/macros.rs and ra_ap_syntax/writer.rs, typescript fields/numbered/{holding, placing}.rs); three module files holding code (python settings.rs, walk/named.rs, typescript fields/numbered.rs); 27 module files whose every child is a husk left behind, still moved (python domain/binding_*.rs, fields.rs, imports.rs, scopes.rs, siblings.rs, read_scratch.rs, application/literal_expression_parsing.rs, eight `service_test.rs` test groups, four relation items; typescript two relation items), which would declare missing files | moves.tsv: R1 (brief section 1): `P/N.rs` to `P/N/service.rs` with a module file of `mod` lines; walk fillers to `walk/service.rs` (the contract spec's service); readers to `walk/readers/<c>/composition.rs` (the language spec's reader place); adapter traversals to `writer/service.rs` (the language spec's `adapter-writer`; css and toml, whose `writer/` exists, to `walk/service.rs`); python settings to `settings/types.rs` and `settings/parser_settings/value.rs`; the 27 module files left behind; sheet 5t Files rewritten | PASS (check-files prints nothing for the crate) |
| D3 behaviour behind a trait, no I/O in domain | PASS against the crate's spec (D1): the language spec places the walk and project contracts (traits of `ryo_language`) and lets `src/domain/<concept>` be concept@0.1.3 services, as build 139 has them; I/O is in `outbound/` (filesystem module context, manifests) | none | PASS |
| D4 length rule, no catch-all names | FAIL: six files over `file-length` 0.3.0's 400 lines with no ignore: python project/contract.rs 433, binding_facts/service.rs 416, lexical_facts/service.rs 406, model/schedule/service.rs 417, qualification/constants.rs 403; rust ra_ap_syntax/adapter.rs 432 | moves.tsv: R2 splits by line ranges (project `service.rs` 40-171; binding_facts `resolution/` 254-416; lexical_facts `qualified_names/` 247-406; schedule `phases/` 332-417; qualification `builtins/constants.rs` 181-394; ra_ap_syntax `arguments/` 191-406); every part under 400; no catch-all name | PASS |
| D5 imports; IMPORTS = MAY IMPORT | PASS: check-graph; sheet `IMPORTS: language`, brief `MAY IMPORT: ryo_language only` | none | PASS |
| E1 no open tm-violations row | PASS: V89-V92 FIXED (tm-violations.md:169-172) | none | PASS |
| E2 `crate-<name>` and spec entry | FAIL: the spec entry exists (tm-entries.md:201); no `crate-<lang>` (or `nu-hex-<lang>`) entry for the nine, which the language spec says it stands beside | sheet 5r item 3 drafts the entry; Needs other crates (tm-entries.md) | FAIL until the reconcile pass writes it |
| E3 rules with old paths have new versions | PASS: tm-entries.md:201-207, 210 (re-points of 22, 59, 61, 62, 68, 185, 186) | none | PASS |
| E4 new rules drafted | PASS: the rules this crate relies on are in tm-entries.md (language 0.5.0, contract 0.8.0 in tm-assets) | none | PASS |
| F1 each gain names its keeper | PASS: sheet section 7 rows 3, 4, 5, 12, 24, 31, 33, 39, 44, 45 | row 33's file is now `writer/service.rs`, said there | PASS |
| F2 hot data stays in the store | PASS: fills hand columns through `TableFill::take`/`column`; the named fills of the LEAK move do the same | none | PASS |
| F3 allocation and crossing tests | PASS: allocation.rs restored in all nine, the per-column crossing and steady-state rows (tests.tsv new) | none | PASS |
| F4 PERF TO HOLD | PASS: brief item 5 names the gate cells, the bar-cell rule with nf139, G1 +0.2%, and "none of their own" as gate-outcome.md has it | the LEAK named path's cells named | PASS |
| G1 benchmarks still build | PASS before; the D2 fix moves python's settings, so the Ruff bench's five lines must follow | Needs other crates: benchmarks (sheet 5r item 1) | PASS once benchmarks applies 5r item 1 |
| G2 stderr keys and events | PASS: the nine emit none the gate reads | none | PASS |
| H1 owns one thing | PASS: "the facts of one language" (sheet 1) | none | PASS |
| H2 each lever inside the crate | PASS: sheet 7 "Aim 3" names the levers inside one language (rows 3, 45, the python halves of 31, 33, 44, the 45 `Rows` lines) and those crossing by their nature | none | PASS |
| I1 no open choice; DONE WHEN commands | FAIL: brief.md:67 (parity, prose), :69 (gate lines, prose) | landing-gate.sh step 1 for parity; gate-nocopy.md's G1 (`price-root-split.py`), G3 (`price-malloc-calls.py`), G4 (`nm`) commands | PASS |
| I2 moves cover every file, real | PASS by coverage.py; FAIL by reading: the 27 module files of husks moved while their children stayed behind | left behind (D2 row) | PASS |
| I3 tests.tsv carries every test | PASS: every tip test carried or restated; the LEAK tests restated; the restored adapter tests now beside the files they prove | 11 destinations follow R1; brief counts redone (376 rows) | PASS |
| I4 DONE WHEN runs as written; nothing left to the builder | FAIL: brief.md:61-64 `for L: ..` is not shell; :68 `tm check crates/ryo` names no binary; moves.tsv module files `inbound/contracts.rs`, `walk.rs`, `project.rs` "moved as it is" while `contract.rs` becomes `use_case.rs` and `parse` goes; moves.tsv:87, :488 `named_declarations` `&[]` against the LEAK move; moves.tsv:1088-1093 put the moved relations at `src/domain/relations/<rel>/item.rs` with no module file and left python's and rust's own `fills!` items over a relation the catalog no longer has; `Fillers::named` (the one default body the tip inherited) written by no row | DONE WHEN as `for L in ..; do ..; done`; module files given exactly (27 rows); the LEAK move made whole (sheet 5L: `domain/indent_region/`, `domain/mention/`, use case, walk service, fixtures, frozen keys); `named` written in all nine | PASS |
| I5 contracts compile together | PASS by stub-compile.md (0 errors, 0 warnings) | listing lines changed: re-run by reconcile | PASS (re-run owed) |
| J1 quotes match | PASS (check-quotes) | none | PASS |
| J2 ledger fates | PASS (check-ledger) | none | PASS |
| J3 summary matches the listing | FAIL: summary.md:39 shows `target_version()` public (api.txt:112 private); :48 shows `walk_words`, `walked_rows`, `walked_keys`, `grown_source` public (private); :89 names `crate-languages`/`nu-hex-languages`, which exist nowhere; :119 counts 467 and 183 lines | summary rewritten on those lines; the LEAK move in promise 5 | PASS |
| K1 nodes and edges match the listing | PASS: dataflow.dot cluster_languages has each crate's `linked()` and fixtures factories and its private body | the settings tooltip follows on the next dataflow.py run (5r item 4) | PASS |
| K2 dataflow.py passes | PASS (no languages line) | none | PASS |
| K3 composition probe | PASS by stub-compile.md | re-run owed | PASS |
| L1 no language concept outside languages/ | PASS (leaks.py 0; the two LEAK relations now live in python and rust) | the move made whole (I4) | PASS |
| L2 no rule concept | PASS (leaks.py) | none | PASS |
| L3 relations declared by a language | PASS: `indent-region` and `mention` declared through `named_declarations` | none | PASS |
| L4 packs only under tools/ and languages/*/benchmarks | PASS: the three linter benchmarks stay in their language folders | none | PASS |
| M1 new semantic families without a contract change | PASS: a language adds a relation through `named_declarations`/`Fillers::named` (the LEAK move is its first use) or the catalog | none | PASS |
| M2 a relation may come from another library | PASS: python's binding relations already come from its own model, not the parser | none | PASS |
| M3 repository-wide answers reach rules | PASS: the project contract and the notes carry repository facts | none | PASS |
| M4 a whole-program phase could precede | PASS: the languages own no phase order | none | PASS |
| M5 nothing semantic folded or dropped | PASS: python's 49 fills, model and binding relations carried; the two LEAK relations keep their rows | none | PASS |

Fails before: A5, A7, D2, D4, E2, I1, I2 (read), I4, J3 (9). Fails after: E2 (needs tm-entries.md). Conditional on
others: G1 (benchmarks).

## Needs other crates

1. **benchmarks**: the Ruff bench (`composition/commands.rs:87, :187, :295`, `measure.rs:295`, `targets.rs:9`) names
   `ryo_python::settings::parser_settings::value::PythonParserSettings` and
   `ryo_python::settings::types::PythonTargetVersion`; benchmarks/sheet.md:341 likewise.
2. **outbound/language**: `contract::routes_frozen` digests each relation of `named_declarations()` under its declared
   name with the count and digest it computes for a catalog relation, so python's and rust's frozen tables, re-keyed
   `IndentRegion` -> `indent-region` and `Mention` -> `mention` (moves.tsv rows), prove the rows did not change.
3. **tm-entries.md**: the nine `crate-<lang>` entries and their `nu-hex-<lang>` placements (sheet 5r item 3 has the
   line).
4. **The reconcile pass**: re-run the stub compile and the probe over the changed listing lines; regenerate dataflow.dot
   (the settings tooltip).

## Owner questions

None. Every fix follows a written rule (PATTERN.md sections 2-3, the language spec's reader and adapter-writer places,
the file-length rule, leaks.md item 1).
