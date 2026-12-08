# QA: domain/ryoql

Design review on 4 December: **PASS**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.7`.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL | ” heading at review4-ryoql/last.txt:4. Lines 5–7 give exactly the three findings requested in items 2–4.; 2. PASS — H3(d). fit.rs:166–174 wires LocalCatalog, LocalOperators and LocalInstruments into the checker. brief.md:78 specifies the same local mocks.; 3. PASS — D7. spec.md:517 assigns Execute one preparation per target and compatible load, including unclaimed targets. brief.md:334–338 and sheet.md:672 agree with upgrades.md:380. Programs prepares each rule’s plan at load.; 4. PASS — D8 probe wiring. fit.rs:124,150,363 implement the three dependency traits locally. fit.rs:172–174 passes those implementations to RyoQL’s own services, as spec.md:616 requires.; 5. FAIL — D8 across all eight pages. qa.md:44 says “Only the three contract runners ship under fixtures.” qa.md:26 likewise describes shared conformance cases. This contradicts the production-only API (api.txt:536), the featureless crate (sheet.md:841), and the private tests and mocks specified at brief.md:78, moves.tsv:172 and tests.tsv:41–43. The probe itself uses local mocks (fit.rs:174). |
| 4c | round 4b's remaining items (qa.md left out) | PASS |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/ryoql.md` of the evidence repository (lines re-checked since are in the table above).

## Implementation review, 8 December

The [package inventory](spec.md#package-suites-and-migration) maps each of the fifteen specified replay files and the three additional parser phases to its independent assertion. The default run produced passing reference, measurement and oracle checks for all eighteen case IDs. The [Django capture](../../../../crates/domain/idiomatic-sh-ryo-ryoql/tests/fixtures/check/django/case.toml) identifies the executable, request and source revisions. Its historical front-end records supply written names, source spans, fragment signatures and linked outputs. The instrumentation counts come from the signed RyoQL instrumentation contract.

### What actually ran

At `8527d5d5b5`, the suite directory, the eighteen source links in the spec and the native executable’s `--list` matched exactly. The default run verified eighteen capture digests, fifty-four preparations and runs, seventy-eight named oracle assertions and 810 individual point, count and outcome expectations. Package checks passed 87 unit tests, the external Django reader and allocation tests, both Cucumber scenarios (six steps), strict all-target Clippy and native Tastemaker (zero findings and zero suppressions).

The [fourteen refusal inputs](../../../../crates/domain/idiomatic-sh-ryo-ryoql/src/check/service_test/refusals.rs) exercise the actual checker. They compare the source identity, exact byte span and complete transported error text with the original admission program’s `--refusal` output, including an imported fragment whose own span differs from its caller’s. The [migration ledger](tests.tsv) identifies each ported test’s current owner.

### I11 method measurements

At `8527d5d5b5` all 24 comparisons to build 139 passed. Each row summarizes fourteen candidate observations at each size (two independent blocks of seven); the percentage range uses each pair’s actual N and 4N, including both signs. The two front-only operations have measured costs at both sizes. Their historical checker also lowered plans, so those two rows have no comparable historical operation.

| Operation | N = 12, ns/element | 4N = 48, ns/element | Observed paired change (%) | Frozen comparison |
|---|---:|---:|---:|---|
| `syntax_read` | 2,755.42 | 2,729.17 | -1.54 to -0.58 | 3/3 passed |
| `syntax_root` | 2,750.83 | 2,723.96 | -1.46 to +1.30 | 3/3 passed |
| `syntax_fragment` | 35,095.83 | 34,802.08 | -1.45 to -0.39 | 3/3 passed |
| `syntax_bundle` | 212,000.00 | 211,770.83 | -0.74 to +1.12 | 3/3 passed |
| `parse_rules` | 3,247.08 | 3,150.00 | -4.24 to -1.32 | 3/3 passed |
| `parse_modules` | 207,125.00 | 207,437.50 | -0.63 to +0.92 | 3/3 passed |
| `check` | 442,458.33 | 443,020.83 | -0.34 to +0.99 | New operation |
| `check_parsed` | 225,083.33 | 223,125.00 | -3.02 to -0.31 | New operation |
| `check_locate` | 148.33 | 144.90 | -3.32 to +0.21 | 3/3 passed |
| `check_summary` | 2,711.25 | 2,656.25 | -2.65 to -0.19 | 3/3 passed |

A previous run on `e95398f4a4` found a confirmed 4N regression in `check_summary` (reference maximum **3,154.17** vs candidate minimum **3,262.50** ns/element, then **3,216.67** vs **3,272.92**). The candidate allocated a temporary vector per step and built owned names again for repeated reads. It now checks canonical borrowed spellings against the result and owns each first-use relation once. The [historical summary projection](../../../../crates/domain/idiomatic-sh-ryo-ryoql/benches/archive/sources/link-observer.rs.in) reproduces the two fields of build 139’s `query_language/src/inbound/use_cases/typecheck/use_case.rs` at lines 162–171, including the original owned relation and operator spellings. Both arms receive the already-linked program.

#### Earlier implementation checkpoint

The candidate at `dc4de03abf` ran the original Django LOG009/E902 mix and all twelve captured fragments. The table shows the median candidate cost per element across fourteen observations at each size and the range of the fourteen paired changes. Both blocks ran the historical and current implementations in the same session. Each comparable operation received three verdicts covering N, 4N and a relative growth regression accompanied by a slower 4N. All twenty-four passed. The two front-only checks have candidate measurements because build 139 combined admission with subsequent plan lowering.

| Operation | N = 12, ns/element | 4N = 48, ns/element | Observed paired change (%) | Frozen comparison |
|---|---:|---:|---:|---|
| `syntax_read` | 2,985.42 | 2,944.79 | -1.83 to -0.18 | 3/3 passed |
| `syntax_root` | 2,988.75 | 2,953.12 | -1.44 to -0.68 | 3/3 passed |
| `syntax_fragment` | 36,816.67 | 36,447.92 | -1.39 to +0.17 | 3/3 passed |
| `syntax_bundle` | 219,041.67 | 221,250.00 | +0.58 to +9.80 | 3/3 passed |
| `parse_rules` | 3,417.08 | 3,321.88 | -4.20 to -1.78 | 3/3 passed |
| `parse_modules` | 212,458.33 | 214,583.33 | +0.17 to +1.63 | 3/3 passed |
| `check` | 451,208.33 | 451,041.67 | -0.52 to +0.71 | New operation |
| `check_parsed` | 224,041.67 | 221,354.17 | -2.16 to +0.93 | New operation |
| `check_locate` | 333.71 | 327.60 | -4.79 to +1.28 | 3/3 passed |
| `check_summary` | 3,293.33 | 3,275.00 | -2.94 to -0.22 | 3/3 passed |

The first comparison found four regressions. Removing repeated column tokenization and restoring the boxed alias spelling reduced the candidate’s retained root parse to the reference’s 8,112 bytes across 101 allocations. A separate differential check agreed on all 20,200 ordered mutations of the captured programs. These are package-level observations. RyoQL has no registered keyed performance limit. Engine instruction counts, allocated calls, start-up and final findings still require the assembled engine under I7–I10.

Run the existing joined package comparison from the repository root on Linux. It builds both native workers, selects an allowed CPU and measures all ten operations and compares the eight with a predecessor.

```sh
crates/ryo/scripts/compare-domain-growth.sh idiomatic-sh-ryo-ryoql 2a207464cebad3f30235abc5c9276de4bc6a1e9e
```

To run the two Cargo entry points directly, start from a checkout that contains the build-139 commit and use a fresh output directory. The archive command constructs the historical native worker from the committed source and templates.

```sh
scratch=$(mktemp -d)
cargo bench --manifest-path crates/ryo/tmp/Cargo.toml --locked -p idiomatic-sh-ryo-replay --bench archive -- build-ryoql "$scratch/reference"
cargo bench --manifest-path crates/ryo/tmp/Cargo.toml --locked -p idiomatic-sh-ryo-ryoql --bench performance -- --compare-growth "$scratch/reference/performance"
```

### Follow-up review

Claude Code Opus checked the eighteen suites against their independently produced expectations, all ten timing registrations, constructor injection and the first-use ordering of the summary. Three findings changed this package.

- Each migration obligation now names its current file and executable Cargo test in the [test inventory](tests.tsv). The requirements table links directly to the tests. One additional Rust test checks that the accepted query hands its caller back the original written root and its hosted and named relation declarations.
- The [behaviour section](spec.md#7-behaviour) distinguishes its narrative scenarios from the two original runnable Cucumber scenarios. The named Rust tests cover rule ordering, whole-catalog refusal, reuse of parsed fragments and source attribution. A real recorder snapshot checks completed calls for all thirteen instrumentation points.
- The [historical refusal capture](../../../../crates/domain/idiomatic-sh-ryo-ryoql/tests/fixtures/check/django/controls/front-refusals.capture) stores the scenario, root, optional fragment, exact message, source identity and start/end offsets. The ten signed front-end examples and four retained compiler cases each use the original build-139 admission executable. The test reads those same bytes. The [capture manifest](../../../../crates/domain/idiomatic-sh-ryo-ryoql/tests/fixtures/check/django/case.toml) records the capture digest and the SHA-256 of all six historical client inputs.

After building the archive, each capture row can be regenerated by passing its second field (the root) and, when present, its third field (the fragment) to `"$scratch/reference/target/release/admission" --refusal`. The process writes the final four tab-separated fields verbatim. All fourteen capture rows reproduced byte-for-byte. The full package test run after review passed 88 unit tests, both integration targets and the six executable Cucumber steps.

### Joined Operators and RyoQL handoff, 8 December

Independent checkout `dffb2977ee4928231b37e767a3ad67684c97ce29` combines RyoQL `07c1c242b3` with Operators `47ecbd6cda`. The clean-checkout I11 command above passed all 24 comparisons to build 139. It measured all ten public operations at 12 and 48 inputs. Front-only `check` and `check_parsed` retain candidate measurements. The package has no registered numerical limits.

The plain Cargo bench completed 54 replays across 18 named cases and printed 1,034 passing checks. Cargo passed 88 unit tests, its separate allocation and public contract tests, and both Cucumber scenarios with six steps. A separate Rust client called all ten public operations directly on the two original document bundles. The signed external caller also ran its named-schema recording test. The archived Rust clients reproduced all 27 admission lines, 808 phase lines, seven named-schema columns and fourteen complete refusal messages with source and byte ranges. All fourteen RyoQL source files are byte-identical to the inputs submitted by the Django image and to their build-139 Git blobs.

For performance-history row 45, the rewrite commit names 21 optimized rule roots and one shared fragment. The handoff read those 21 roots plus the two actual consumers of the fragment, PLR1733 and PLR1736. Both public front ends accepted all 23 on each of three source revisions, `de54deaab0` (rewrite), `5e10c3cbdd` (fast Python fork) and `2a207464ce` (build 139). The original and current clients agreed on every parsed root step count, fragment count and admission verdict. The published 19.93 to 15.00 CPU-second figures apply to the historical assembled engine; full-image timing and findings parity remain with I9.

The original handoff at `dffb2977ee` identified two external type paths that B2 could not compare. Operators defines `PlanParameter.name`’s type at `types::arguments::ParameterName` and the element of `QuerySummary.operators` at `types::name::OperatorName`. Both public facade names compiled in the consumer. The subsequent joined comparison resolves these definitions using Operators’ compiled public exports. [Historical checkpoint commands and receipts](https://github.com/idiomatic-sh/idiomatic/tree/16087d77805732dc5583e32c1194f2b0eb12ba82/handoff/ryoql-20261208)

### Published draft handoff

RyoQL draft #103 is based on Operators draft #102 in GitHub stack #101. Bead `ryo-fmx3.1.13.23.5.9` remains open. Commit and push each turn. The QA-only change from `5c4371e908` is included. The full per-query outputs, comparison logs, SHA-256 manifest, and standalone audit clients are preserved with the [immutable historical checkpoint](https://github.com/idiomatic-sh/idiomatic/tree/16087d77805732dc5583e32c1194f2b0eb12ba82/handoff/ryoql-20261208). The 23 requests ran on each of the three stated sources. The ten method prices used a separate two-root workload.

To reproduce the signed interface comparison, build both crates' rustdoc JSON into the same Cargo target directory. The checker resolves each external public field type against the actual defining crate's exports. The expected public names remain usable by callers.

```bash
m=crates/ryo/tmp/Cargo.toml
for p in idiomatic-sh-ryo-operators idiomatic-sh-ryo-ryoql; do
  cargo +nightly-2026-08-01 rustdoc --offline --locked --manifest-path "$m" -p "$p" --lib -- -Z unstable-options --output-format=json --document-hidden-items || exit 1
done
target=$(cargo +nightly-2026-08-01 metadata --no-deps --format-version=1 --manifest-path "$m" | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
for lib in ryo_operators ryo_ryoql; do
  python3 crates/ryo/design/contracts/checks/listing-diff.py "$lib" "$target/doc/$lib.json" crates/ryo/design/contracts || exit 1
done
tm --root crates/ryo --json check crates/domain/idiomatic-sh-ryo-ryoql
cargo +1.100.0 test --offline --locked --manifest-path "$m" -p idiomatic-sh-ryo-ryoql
cargo +1.100.0 clippy --offline --locked --manifest-path "$m" -p idiomatic-sh-ryo-ryoql --all-targets --all-features -- -Dwarnings
```

The latest joined scoped native check reported zero findings and zero suppressions. The compiled two-crate listing comparison exited zero after resolving the two physical private module origins against their exported names. Complete whole-workspace verification after the outstanding Operators source work. Mutation checkouts deliberately used to demonstrate failing controls are excluded from the product branches.

The joined B2 verifier rejected a nominal-identity substitution in the actual RyoQL rustdoc JSON. In a temporary copy, change only the resolved ID on the public `PlanParameter.name` field from Operators' `ParameterName` to Operators' `OperatorName`, preserving its written path. Keep the compiled Operators JSON beside it. The signed checker exits 1 and identifies the exact old and substituted field types. Both comparisons exit zero for fresh format-61 JSON built together from the joined checkout. A bare imported name, a qualified facade name and a locally renamed import select the same nominal ID. Missing defining JSON and incompatible format versions each produce a specific error. The command checks both crate listings so an incorrect export in the defining crate is also visible.

### I11 after the Operators independent review

On 2026-12-08, the published RyoQL commit `637c61d09b` included the reviewed Operators commit `60c7f12da6`. The clean-checkout command above ran fourteen pairs at 12 and 48 inputs and passed all 24 comparisons against build 139. The eight comparable operations each passed at both sizes and for relative growth accompanied by a slowdown at 48. Front-only `check` and `check_parsed` have candidate measurements at both sizes. RyoQL has no registered package numerical limits. The assembled Python timing and findings remain under I9. [Raw observations, verdicts and input hashes](https://github.com/idiomatic-sh/idiomatic/tree/59f33cdc8b912fa1bfaae37c83d6c3a3ba45ccf8/handoff/ryoql-20261208/receipts/i11-637c61d09b)

### Paired comparison and move audit after the cursor changes

On 2026-12-08, both package commands exited 0 on published source `b8668d43e4` with Operators `d0e6ef9c6f`. The comparison against build 139 returned the same 24 passing verdicts as on `637c61d09b`. All ten operations were measured at 12 and 48 inputs across fourteen pairs. The two front-only operations have candidate measurements; package numerical limits remain unregistered. Default Cargo replay completed 54 samples in 18 cases and printed 1,034 passing checks including twenty ordinary performance measurements. [Exact commands, raw observations and complete default output](https://github.com/idiomatic-sh/idiomatic/tree/d7e684440037de57d592923cb0a5818f4dbcf55d/handoff/ryoql-20261208/receipts/i11-b8668d43e4)

D2 reported 23 stale destinations in the migration ledger. The corrected rows point to compiled service functions, typed diagnostic and lexicon owners, and actual parser tests. All 24 named cases in the original Winnow adapter test have matching named tests across five current owners. The full contracts `checks/check-files.py` exited 0 with no diagnostics. Restoring the former conditions interface path independently reproduced its line-6 diagnostic.

### Joined verification after independent Claude Opus review (8 December 2026)

Restacked RyoQL onto reviewed Operators commit `a3251cadf5` (which resolves all five findings from the independent Claude Opus review of `7b69de261a`/`8848ffea6d`). On the joined workspace (`crates/ryo/tmp/Cargo.toml`):
- `cargo fmt --all -- --check`, `cargo-machete` (all eight workspace members), `cargo-deny check bans licenses sources`, `RUSTFLAGS=-Dwarnings cargo check --workspace --all-targets --all-features --locked --offline`, and `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` all exited 0.
- `cargo test --workspace --all-features --locked --offline --no-fail-fast -- --test-threads=1` passed across all joined crates (including 88 RyoQL unit tests, 1 allocation test, 1 contract test, 6 Cucumber BDD steps, and 426 Operators library tests).
- Two-crate rustdoc JSON B2 comparison (`listing-diff.py` for `ryo_operators` and `ryo_ryoql`) and full contracts D2 (`checks/check-files.py`) exited 0.
- Scoped native Tastemaker (`tm --root crates/ryo --json check`) reported zero findings and zero suppressions for both `idiomatic-sh-ryo-ryoql` and `idiomatic-sh-ryo-operators`.
- Ordinary `cargo bench -p idiomatic-sh-ryo-ryoql --bench performance` passed all 18 cases (54 samples, 1,034 checks) with linear N/4N timings across all ten operations.

Beads `.8` and `.9` remain open pending downstream joined consumer verification (`domain/plan` and `domain/programs`).
