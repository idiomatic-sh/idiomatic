DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
# inbound/validate: the work order (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/inbound/idiomatic-sh-ryo-validate
1. MOVE (moves.tsv, 39 rows: 3 path-only (incl. src/cases.rs, the case runner), 3 signature, 27 rewritten (24 new files, use_case.rs, the SDK's fn invalid, use_cases.rs:8), 3 restored-main, 3 left-behind)
   2a207464c  crates/ryo/crates/core/src/inbound/use_cases/validate{.rs,/interface.rs}   -> src/inbound/use_cases/validate{.rs,/interface.rs}   path-only
   2a207464c  .../validate/types.rs, errors.rs; values descriptions/types.rs:205-214 (ValidateReport) -> validate/{types,errors}.rs   signature
   2a207464c  .../validate/use_case.rs; sdk resources/query/validate/schemas.rs:152-162 (fn invalid) -> validate/use_case.rs   rewritten (sheet 5c)
   f4ae3bd802 .../validate/{use_case_test.rs, acceptance.rs, acceptance.feature}          -> validate/use_case_test.rs   restored-main, restated over fakes
   new        Cargo.toml, src/lib.rs, module files, src/outbound/{check,judge}/{interface,factory,adapters/<a>/adapter,adapter_test,fixtures/fake,fixtures/contract}.rs
   LEFT BEHIND query_language typecheck/use_case.rs:135-174, keeper.rs, service.rs `refused`   to domain/ryoql and domain/plan
   LEFT BEHIND values StepCount (to domain/operators); the SDK's validate schemas.rs mapping (decision 5); main's QueryLanguagePort and kind_refusal
2. BUILD TO api.txt (23 public lines: 11 USE CASES, 5 PORTS, 7 FACTORIES; 0 private). The built crate's generated listing must equal it.
3. MAY IMPORT: idiomatic-sh-ryo-relations, -operators, -ryoql, -plan, -language. Outside: thiserror. Dev: the same five with feature `fixtures`; no store, no other inbound crate, no application crate.
4. TESTS (tests.tsv, 13 rows): 5 restated from main (succeeds, refuses, fails, 2 scenario outlines as rows), 6 new in this crate (empty vocabularies, the crossing count, 4 port-contract runs), 2 restated at the SDK seam owned by edges/sdk (the oracle). No allocation test: no table type crosses this crate (sheet 9).
5. PERF TO HOLD: none of its own (perf-gains.tsv names no row for it). Gate cells it answers for: G1 instructions for `ryo_validate::` no more than +0.2% of build 139's core validate functions (crate-map.tsv), G3 allocator calls +0.5%; the Asymptote ratchet `performance query/validate cpu-ms best 0.022` (crates/ryo/.asymptote/operations/bf77391c...lock:7), run by the command line's bench. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139 re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED. EXPECTED IMPROVEMENTS: none.
6. TASTEMAKER (tm-entries.md, inbound/validate): crate-validate, nu-hex-validate, internal-package-allowlist on crates/inbound/idiomatic-sh-ryo-validate/Cargo.toml (relations, operators, ryoql, plan, language).
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-validate -sss > /tmp/ryo_validate.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_validate /tmp/ryo_validate.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-validate --features fixtures   passes the 11 tests of tests.tsv whose destination is in this crate, by name
   cargo test -p idiomatic-sh-ryo-sdk --test validate_contract   passes both oracle tests (with the edges/sdk build)
   cargo tree -p idiomatic-sh-ryo-validate -e normal --depth 1 --prefix none   lists exactly the five crates of 3 and thiserror
   (cd crates/ryo && ../../target/release/tm check)   exits 0 with no finding under crates/inbound/idiomatic-sh-ryo-validate
   git grep -n 'typecheck_kinds\|QueryLanguagePort\|ryo_core' -- crates/ryo/crates/inbound/idiomatic-sh-ryo-validate   prints nothing
8. DO NOT: add a public item or a file not on the sheet; lower, check or judge anything in this crate; change the ValidateUseCase trait; skip or ignore a test.
DECIDED: DECISIONS.md 18.2, accepted 29 Nov (owner: accept all picks for now): fill Uncompilable from PlanError::Unplanned/MissingEmit with a new oracle row; the variant stays in validate, the SDK and the command line
DECIDED: DECISIONS.md 18.5 and 18.6, accepted 29 Nov (owner: accept all picks for now): the SDK re-exports this crate's types; the oracle's 29 refusal rows proved equal in meaning by the generator, not in bytes
```

$CONTRACTS = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. Moves and tests are written to the recommendations; a builder starts only once each BLOCKED line is answered.
