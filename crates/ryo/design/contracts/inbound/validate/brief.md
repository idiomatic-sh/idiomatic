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
3. MAY IMPORT: idiomatic-sh-ryo-relations, -operators, -ryoql, -plan, -language. Outside: thiserror. Dev: the same five with feature `fixtures`; no store, no other inbound crate, no application crate.  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
4. TESTS (tests.tsv, 16 rows): 5 restated from main (succeeds, refuses, fails, 2 scenario outlines as rows of succeeds and refuses; succeeds and fails also take the SDK schemas_test rows edges/sdk/tests.tsv:82-83 restates here), 6 new in this crate (empty vocabularies, the crossing count, 4 port-contract runs): 9 test functions here; 2 oracle tests owned by benchmarks at tools/benchmark/tests/validate_contract.rs (they read benchmark packs, leaks.md item 24); 2 owned by edges/sdk in its tests/validate_contract.rs (the neutral refusals; main's 17 operator-example rows); 1 listing row. No allocation test: no table type crosses this crate (sheet 9).  [changed: REVIEW 29 Nov: I3, I4, L4: was "13 rows ... 2 restated at the SDK seam owned by edges/sdk (the oracle)"]
5. PERF TO HOLD: none of its own (perf-gains.tsv names no row for it). Gate cells it answers for: G1 instructions for `ryo_validate::` no more than +0.2% of build 139's core validate functions (crate-map.tsv), G3 allocator calls +0.5%; the Asymptote ratchet `performance query/validate cpu-ms best 0.022` (crates/ryo/.asymptote/operations/bf77391c...lock:7), run by the command line's bench. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139 re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED. EXPECTED IMPROVEMENTS: none.
6. TASTEMAKER (tm-entries.md, inbound/validate): crate-validate, nu-hex-validate, internal-package-allowlist on crates/inbound/idiomatic-sh-ryo-validate/Cargo.toml (relations, operators, ryoql, plan, language).
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-validate -sss > /tmp/ryo_validate.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_validate /tmp/ryo_validate.api   prints nothing and exits 0 (CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)  [changed: REVIEW 29 Nov: I1, I4: "rustdoc JSON may stand in" was an open choice]
   cargo test -p idiomatic-sh-ryo-validate --features fixtures   passes the 9 tests of tests.tsv whose destination is in this crate, by name (succeeds, refuses, fails, no_language_linked_asks_no_kind, each_collaborator_is_crossed_once_per_request, check_ryoql_adapter_passes_the_contract, check_fake_passes_the_contract, judge_plan_adapter_passes_the_contract, judge_fake_passes_the_contract), 0 ignored  [changed: REVIEW 29 Nov: I4: was "the 11 tests": 11 rows, the 2 scenario outlines being rows of succeeds and refuses]
   cargo test --manifest-path tools/benchmark/Cargo.toml --test validate_contract   passes query_validate_answers_the_contract_the_oracle_records and a_kind_no_linked_language_has_is_refused_where_the_comparison_is_written (with the benchmarks build)
   cargo test -p idiomatic-sh-ryo-sdk --test validate_contract   passes validate_refuses_each_construct_from_its_own_query and validate_accepts_each_operator_example (with the edges/sdk build)  [changed: REVIEW 29 Nov: I4, L4: was "cargo test -p idiomatic-sh-ryo-sdk --test validate_contract passes both oracle tests"; LEAK 29 Nov moved the oracle to tools/benchmark]
   cargo tree -p idiomatic-sh-ryo-validate -e normal --depth 1 --prefix none   lists idiomatic-sh-ryo-validate itself, then exactly the five crates of 3, idiomatic-sh-ryo-measure and thiserror, nothing else  [changed: REVIEW 29 Nov: I4: the first line of the output is the crate]  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
   (cd crates/ryo && ../../target/release/tm check)   exits 0 with no finding under crates/inbound/idiomatic-sh-ryo-validate
   git grep -n 'typecheck_kinds\|QueryLanguagePort\|ryo_core' -- crates/ryo/crates/inbound/idiomatic-sh-ryo-validate   prints nothing
8. DO NOT: add a public item or a file not on the sheet; lower, check or judge anything in this crate; change the ValidateUseCase trait; skip or ignore a test.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/19-validate.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `ValidateUseCaseImpl::new`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_scheduler::GateKit` in the product and gate images)
   POINTS: `validate.validate` (`Validate`); `validate.validate.kinds` (`Kinds`); `validate.validate.check` (`Check`); `validate.validate.judge` (`Judge`); `validate.validate.locate` (`Locate`)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      tokens and grammar inside the check: none: per-token
   SWAPPABLE PARTS: the check adapter over ryoql -> `ryo_validate::CheckPort` (already injected); the judge adapter over plan -> `ryo_validate::JudgePort` (already injected); the language port -> `ryo_language::LanguagePort` (already injected)
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `Kit::all_off()` and its `fixtures`: `validate/validate` over the 45 frozen queries, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingKit, CountingAllocator)
   DO NOT: time, count or trace anything outside the injected kit; import profile_tools; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN:
   cargo bench -p idiomatic-sh-ryo-validate --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_validate --by-crate --observers all --out /tmp/ryo_validate-profile   exits 0 and writes /tmp/ryo_validate-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static inbound/validate && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_validate-profile --crate ryo_validate   prints nothing
DECIDED: DECISIONS.md 18.2, accepted 29 Nov (owner: accept all picks for now): fill Uncompilable from PlanError::Unplanned/MissingEmit with a new oracle row; the variant stays in validate, the SDK and the command line
DECIDED: DECISIONS.md 18.5 and 18.6, accepted 29 Nov (owner: accept all picks for now): the SDK re-exports this crate's types; the oracle's 29 refusal rows proved equal in meaning by the generator, not in bytes
```

$CONTRACTS = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. Moves and tests are written to the recommendations; a builder starts only once each BLOCKED line is answered.
