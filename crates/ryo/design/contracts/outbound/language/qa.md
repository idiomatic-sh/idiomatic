# QA: outbound/language

Current verdict: **PASS (ruled)**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.10`.

Reviewer items not counted, by the coordinator's ruling:

- a probe asserting what its own local mock returns uses no other crate's test code (D8 is met).

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | ? |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL |  |
| 4c | round 4b's remaining items (qa.md left out) | FAIL |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/language.md` of the evidence repository (lines re-checked since are in the table above).

## Build QA & Independent Claude Code Opus Review (9 Dec, `claude/ryo-tree-language`)

Built `crates/ryo/crates/languages/interface` (`idiomatic-sh-ryo-language` / `ryo_language`) on the 5-ring `domain-adapter@0.1.0` + `domain-benchmarks@0.3.2` layout (4 top-level concepts: `author`, `connection`, `walk`, `project`).

### Independent Claude Code Opus Review Disposition (`e3b60e5b37`)
- **BLOCKING (2/2 fixed)**:
  - **B1**: Rewrote `tests/ui/fail_filler_writes_another_relation.rs` so the E0308 type mismatch stays inside the test file (verified 0 `/workspaces` paths across all `tests/ui/*.stderr`).
  - **B2**: Added all missing `tests.tsv` named tests: `a_fill_writes_every_column_of_every_row`, 3 fixed-word tests in `src/connection/service_test.rs`, and all 9 frozen/routes/rows contract tests in `tests/suites/{frozen,rows}/contract.rs`.
- **MAJOR (8/8 resolved)**:
  - **M1**: Removed all `::ryo_relations::`, `::ryo_symbols::`, `::ryo_operators::` references from `no_fillers!`, `no_filler!`, `filler_method!`, and `fills!`; verified `tests/ui/pass_every_filled_relation_answered.rs` compiles using only `ryo_language::*`.
  - **M2**: Replaced `&mut dyn FnMut` in `FillerWriter` with static monomorphized `FillRunner<R>` + generic `FillerWriter<'o, R, P>` (zero indirect calls per row, zero `Vec<CellWord>` field under `no-cell-copies`, `const` column-width assertion).
  - **M3**: Guarded `FillerWriter::{partial, partial_at}` with `partial_state(self) == PartialState::Empty` before allocating `String`; verified 0 heap blocks on repeated partial reports under DHAT.
  - **M4**: Cleared `storage.scratch` on every exit path of `Keys::intern_key`; added public-API-only regression test.
  - **M5**: Restored `idiomatic-sh-ryo-language` to `domain-packages` in `crates/ryo/tastemaker.toml`; added narrow seams in `static-domain-interfaces@0.2.0` restricted to `ManifestReader::read` and the 6 spec-sanctioned plugin traits (`WalkEngine`, `ProjectEngine`, `NumberedReader`, `FactSource`, `FileProject`, `IdentifierTest`); re-validated `1 version(s) hold`.
  - **M6**: Documented dev-only `idiomatic-sh-ryo-store` dependency in `spec.md` §4 (zero runtime `store` dep; keeps tests/replays strictly compliant with `no-cell-copies` without weakening the rule).
  - **M7**: Buffered rows and partials in `ProjectFileRows` inside `LanguagePort::project` and drained to caller `RowWriter` only after all languages succeed and pass receipt + unlisted-manifest validation; added zero-leak regression test.
  - **M8**: Changed `literal` constructors (`ParseConfigurationIdentity`, `SkippedDirectory`, `Why`, `ManifestName`) to panic on invalid UTF-8 (compile-time error in `const` contexts) with 4 `#[should_panic]` tests.
- **MINOR (fixed)**: Order-insensitive `unlisted` comparison, `(path, state)` dedup for `consulted`, `Path::file_name` + backslash handling in `reads_manifest`, `FileSource::named` reply-count validation & `COUNT_RELATIONS`, `Fill::Absent` spare return guard, compile-time duplicate `key(...)` check in `fills!` + UI test `fail_fills_duplicate_key_clause`, checked `kinds!` const bounds & contiguous discriminants, single-call enforcement in `Lend::visit`, `SymbolTable::intern` range check, `decoded::exact_digits` parity tests, `reads!` `$symbols` hygiene, `::core::env!` in `language_crate_version!`, fixed `Manifest` doc comment, fixed `fail_manifest_reader_writes_another_relation`, replaced `FLOAT_TEXT_BYTES` misuse with exact `KIND_COUNT` + expanded DHAT allocations for keyed & repeated-partial fills, updated stale paths in `spec.md`.

### Live Verification Summary
- `cargo +1.100.0 fmt --check`: PASS
- `cargo +1.100.0 clippy --workspace --all-targets --all-features -- -D warnings`: 0 warnings
- `cargo +1.100.0 test -p idiomatic-sh-ryo-language --all-features`: 180 unit + 17 contract + 2 DHAT allocation + 1 compile_fail (22 UI cases: 5 pass + 17 fail) = 200/200 passed
- 4-corpus replay (`--samples 3`): `CHECK-SUMMARY passed=1072 failed=0`
- Divan growth (`--sample-count 1`): all 4 PASS (`author -35.9%`, `connection -79.5%`, `walk -9.5%`, `project -19.3%`)
- `tm --root crates/ryo check crates/languages/interface`: 0 findings, 0 suppressed
- B2 API diff (`listing-diff.py ryo_language`): 0 diff; `contract_listings_test.py`: 11/11; `check-types.py`: 0 duplicates; `check-graph.py`: 0 failures.
