DROPPED 29 Nov (owner: "crate? delete both.")
DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
# inbound/describe: the work order (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/inbound/idiomatic-sh-ryo-describe
1. MOVE (moves.tsv, 64 rows: 19 path-only, 16 signature, 26 rewritten (17 new files), 3 left-behind)
   2a207464c  crates/ryo/crates/core/src/inbound/use_cases/{list_relations,describe_relation,list_operators,describe_operator}/**  -> src/inbound/use_cases/<same>/**   path-only (module, interface, feature), signature (types, errors, relation use cases), rewritten (operator use cases: no kernel_metadata)
   2a207464c  core/src/cases.rs -> src/cases.rs path-only; core/tests/bdd.rs -> tests/bdd.rs (the four modules only) rewritten
   2a207464c  core/src/domain/relation_lookup/**, values/src/domain/descriptions/{service.rs, service_test.rs, types.rs:6-67}, list_operators/types.rs:12-19  -> src/domain/description/{service,service_test,types}.rs   rewritten / signature (ColumnWords, RelationReadability::DoesNotRead)
   2a207464c  core/src/application/metadata/service.rs:9-11 (kernel_metadata)  -> src/outbound/operator_catalog/adapters/operators/adapter.rs   rewritten
   new        Cargo.toml, src/lib.rs, module files, src/outbound/operator_catalog/{interface,factory,fixtures/fake,fixtures/contract,adapter_test}.rs, src/domain/description/interface.rs
   LEFT BEHIND values descriptions types.rs:69-218 (operators, relations, plan/language, ryoql, validate, table), constants.rs, descriptions.rs; core metadata.rs and service_test.rs; MetadataUseCase; query_language operator_name/operator_named
2. BUILD TO api.txt (54 public lines: 37 USE CASES, 4 PORTS, 13 FACTORIES; 0 private). The built crate's generated listing must equal it.
3. MAY IMPORT: idiomatic-sh-ryo-table, -relations, -operators, -language. Outside: thiserror. Dev: the four with feature `fixtures`, cucumber, cargo_metadata. Never ryoql (decision 3), symbols, validate or lint.
4. TESTS (tests.tsv, 29 rows): 18 carried (relation tests, resolve and description rows, the 7 scenario outlines), 5 restated (the two pins read the catalogs' own lengths; the operator constructors), 6 new (base_is_refused, the word round trip, 2 port-contract runs, 2 crossing counts). No allocation test: no table, row or cell crosses (sheet 9).
5. PERF TO HOLD: none of its own (no perf-gains.tsv row; no benchmark calls it, sheet 8). Gate cells: G1 `ryo_describe::` instructions no more than +0.2% (it is off the lint path, so 0 on every gate workload) and G3 +0.5%. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139 re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED. EXPECTED IMPROVEMENTS: none.
6. TASTEMAKER (tm-entries.md, inbound/describe): crate-describe, nu-hex-describe, internal-package-allowlist on crates/inbound/idiomatic-sh-ryo-describe/Cargo.toml (table, relations, operators, language).
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-describe -sss > /tmp/ryo_describe.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_describe /tmp/ryo_describe.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-describe --features fixtures   passes the 29 tests and scenario outlines of tests.tsv, by name
   cargo tree -p idiomatic-sh-ryo-describe -e normal --depth 1 --prefix none   lists exactly the four crates of 3 and thiserror
   (cd crates/ryo && ../../target/release/tm check)   exits 0 with no finding under crates/inbound/idiomatic-sh-ryo-describe
   git grep -nE '\b(80|34)\b' -- crates/ryo/crates/inbound/idiomatic-sh-ryo-describe/src   prints no catalog-size literal
   git grep -n 'kernel_metadata\|ryo_core\|ryo_values\|ryo_execution' -- crates/ryo/crates/inbound/idiomatic-sh-ryo-describe   prints nothing
8. DO NOT: add a public item or a file not on the sheet; build an OperatorCatalogService or a Languages inside the crate (the edge hands them in); re-offer the grammar; change the four traits; skip or ignore a test.
DECIDED: DECISIONS.md 19.3, accepted 29 Nov (owner: accept all picks for now): the grammar stays in ryoql; the SDK composes it
DECIDED: DECISIONS.md 19.4, accepted 29 Nov (owner: accept all picks for now): pin each count once where the list is defined; this crate asserts the catalogs' own lengths
DECIDED: DECISIONS.md 19.5, accepted 29 Nov (owner: accept all picks for now): the operator pair is handed the catalog, new(catalog)
DECIDED: DECISIONS.md 19.6, accepted 29 Nov (owner: accept all picks for now): tm row V72: one crate, all four use cases name the one `description` concept: the operator report gives its output columns as `ColumnDescription`; operators' `OperatorDescription` lists no output columns today (operators api.txt), so first check that an operator's output columns are fixed by its description alone; if they are not, stop and report, do not invent a field
```

$CONTRACTS = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. Moves and tests are written to the recommendations; decisions 1 and 2 are settled by the review (sheet section 10).
