# Building domain/table

The refactor builds `idiomatic-sh-ryo-table` as a release-group library in `crates/ryo/joined`.
The release cutover and whole-engine measurements belong to the integration work order. At the initial build its sole normal dependency was
`rustc-hash 2.1.3`. The release group still uses the workspace version.
This branch adds one crate above measure at `00721d23d8`.

## Verification in the joined workspace

From `crates/ryo`, select `--manifest-path tmp/Cargo.toml` for table Cargo commands.
The all-target, all-feature compiler and Clippy checks pass with warnings denied. The signed
nightly public API listing matches. All 21 unit cases, 21 public contracts, 16 independent
allocation tests, and the doctests pass. The complete package Tastemaker check reports zero
findings and zero suppressions. Cargo loads the declared native modules from the closed
package tree. Replacing a subject's registration with another one's path failed the native
suite check. Naming an unregistered file failed both the suite and path checks.

The independent baseline uses the work order's original production `src/` at `3f2ad67894`.
Both release binaries checked the same capture, including seven true probes and the span
containing 1,043 input and output rows. With CPU 4 and ten alternating batches of nine
samples per arm, median thread CPU times in nanoseconds per complete case were:

| Case | Original | Refactor |
| --- | ---: | ---: |
| Build the row lookup index | 4,709 | 4,667 |
| Retrieve the seven postings | 209 | 208 |
| Construct all recorded row keys | 292 | 292 |
| Look up the captured columns | 458 | 458 |

All nine synthetic N/4N pairs ran independently of these replay samples.
The [capture and paired comparison instructions](replay.md) rebuild both arms.

## Django replay implementation

At the initial replay implementation the package passed 14 unit cases, 21 public contract cases, 16 independent allocation cases and three doctests. The shared runner passes the paired/invalid report regression. The four real-data cases and nine existing N/4N growth pairs run through the standard performance target. See the [capture and paired package measurements](replay.md) for exact commands, digests and date-independent reproduction.

The primitive slice hash failure recorded in the earlier receipts below is resolved. The transparent `CellWord` uses `zerocopy` for safe allocation-free access to the whole byte slice, preserving the primitive slice's single write to the hasher, including the empty input. The concrete full-engine callers and all required collector readings are integration proofs. The package results establish the component boundary.

The later strict Clippy check with `--no-deps` reaches this table library directly. Its 27 diagnostics are 21 scoped-field visibility findings and six workspace package metadata findings. The library-test target repeats them and adds 14 public port items unused inside the library-test binary. The standard strict check first stops in measure on two scoped fields and the same six metadata findings. The pinned whole-table Tastemaker pass reports 65 broader findings and zero selected replay, suite or closed-placement findings. These include pre-existing scalar naming and module relationships, the error representation, and the prescribed suite and fixture files above the generic file-length limit.

## Moves and integration

`column_index/value.rs` carries build 139's ordered dense and sparse postings
from `finish.rs:3787–3927`, with the retained key and posting buffers owned by
the worker's `IndexSpare`. `inline_key/value.rs` carries the four-word inline
key and borrowed-slice hashing from `finish/inline_key.rs:1–54`.
`Shape` holds one shared column list. `WordMap` snapshots the file prefix
and shares reserved translations. The two contracts let the eventual store
supply readers, writers and worker-local state.

The old executor still uses its current index and key until the store and
operator callers migrate during integration. The table package exports no
test fixtures. Its tests exercise the values and a private local store.

## Public API proof

A downstream Cargo package compiled the reviewed `fit.rs` against the real
library. Its two tests passed. An additional caller exercised borrowed wide
keys, reserved word precedence, compact IDs, error propagation, const
construction and repeated index keys.

The generic listing checker had compared the displayed trait names in rustdoc
with fully qualified contract paths. Even the generated table stub produced
six pairs of differences for prelude bounds. The checker now resolves trait
IDs and handles a single method type parameter's equivalent inline or
`where` bound. The measure and generated table comparisons both pass. An
isolated Rust mutation provided private `shadow::Sync` and
`shadow::CarryNumbers` traits and required an extra `Send` on the mapper.
The checker reported each substituted trait and retained the extra bound.

## Benchmarks and deferred gates

The release Divan target exercises nine operations at 256 and 1,024 columns,
words or rows. It checks both medians before it prints per-element costs at
each size and percentage growth. `bench_report` rejects missing operations,
duplicate or invalid sizes, zero and non-finite durations. In that build the benchmark parser was private to table.
The target layout moves its validation and regression test to the shared replay runner.

The S1 fastapi remeasurement, build-139 image parity, call attribution after
upgrades 1 and 2, allocator gates and product CPU and memory gates remain open.
The old dagster variant-C observation was −0.294% instructions. Fastapi's
−0.068% did not clear its noise rule. This build adds no new full-image result.
`BUILD.md` and `builds/27-gate.txt` match the owner's corrected contract
sheets at `64e9d50a07efdc2142ef5cf561f6a931415201aa`. Those cold targets
include startup, and each judged cell must also satisfy the paired build-139
comparison. The workspace build alone cannot establish either result.

## Derive discrepancy

The independent rustdoc derive audit found one difference. In `api.txt` line
232, append `[derives: Clone, Copy, Debug]` to `AnswerLocation`. The generic
B2 comparison ignores derived implementations. The unchanged contract listing
therefore still differs from the library on this separately checked point.

To reproduce with rustc 1.100.0, compile this as a library. Rust reports both
`missing_copy_implementations` and `missing_debug_implementations`. Providing
`Copy` also requires `Clone`. The coordinator approved these three derives.

```rust
#![deny(missing_copy_implementations, missing_debug_implementations)]
#[derive(Clone, Copy, Debug)]
pub struct Half(u32);
pub struct AnswerLocation { pub line: Half, pub column: Half }
```

## Verification at e57ef19a50

The joined workspace passes B1 (all features and targets, warnings denied),
B2 (public-api display checked against its matching rustdoc JSON), B4
(three doctests, including both compile failures) and B5 (all 44 names
appear in their specified files). The allocation target runs the private
checks together so they share one process and one allocator. All 29 public
aggregate derive sets were inspected, with the exception above.

B3 currently passes 12 of 13 nextest cases. The failing case is
`an_inline_key_compares_and_hashes_as_its_cells`. With `FxHasher`, an
empty slice of transparent logical words and an empty primitive `[u64]`
produce different hashes. The borrowed representation must also agree
with the owned key for hash-map lookup. The workspace does not permit
unsafe casts. An audited slice cast would introduce a second normal
dependency and requires an owner decision. The red test remains enabled.

On the joined workspace, B6 reports six inherited package-metadata
errors. Each of `idiomatic-sh-ryo-execution`,
`idiomatic-sh-ryo-execution-domain` and `idiomatic-sh-ryo-matching` lacks
keywords and categories. The isolated table package with the same lints
passed all-target Clippy with warnings denied. The Ryo and Tastemaker
workspace builds completed with their existing warnings. Tastemaker's
Cargo dependency still pins its own Ryo revision.

Cold Tastemaker validation passed 243 repository definitions and 277
Ryo definitions, with no cached proofs. The scoped I4 check at the
source revision above reported 144 findings across 23 rules and zero
suppressions. They include required scalar/public forwards, raw integer
signatures, value-module and companion expectations, extra interface and
service expectations for the two top-level values, private test-model
namespace and file-length findings, and test files outside the domain
spec's placements. Reproduce from `crates/ryo` with
`tm check --format json crates/domain/idiomatic-sh-ryo-table`. I4 is open.

## Independent review of 780905d6a9

The review confirmed the FxHasher mismatch and identified two holes in the
index tests. At `d144f791f8`, the composite-key cases pin two- and three-cell
keys to build 139's outputs. The warm dense case checks reuse of both offsets
and row storage. Four independent mutations of these mechanisms fail the
corresponding tests. The private mock still opens a fresh spare when it builds
an index. Pool reuse is exercised directly in the index tests.

At that revision, `ColumnIndex::build` and `from_keys` stored one-past-the-end posting offsets
as 32-bit words. The maximum supported indexed **row count** is
`u32::MAX` (4,294,967,295), so the highest **zero-based ordinal** in
that index is `u32::MAX - 1` (4,294,967,294). At `spec.md:489–490`,
replace the indexed-operation limit with that bound. A `RowNumber` can
represent `u32::MAX`, and population counts retain their `usize` bound.
The external fit's ordinal calculation exercises that representation without
building a column index. The spec correction and the `AnswerLocation`
derive correction at `api.txt:232` await upstream reconciliation.

The `inline_key/of` benchmark now uses the engine's `rustc_hash::FxHasher`.
All nine operations report both sizes, and the benchmark report regression
passes. The FxHasher compatibility test remains enabled and failing.

Table's value and test-support placements now target the files that exist
in this package. The measure benchmark report retains its original placement.
A scratch check removed `tests/support/crossings.rs`, moved its contents to
`tests/support/misplaced.rs` and copied them to measure's `tests/support`.
Tastemaker reported the missing required file and rejected both stray paths.

Cold validation again passed all 243 repository and 277 Ryo definitions.
On the reviewed follow-up tests and the new placements, the scoped table
check still reports 144 findings across 23 rules, with zero suppressions.
A full workspace check also reports 16 table `manifest-placements` findings
on the individual required file entries, alongside the original measure
report placement finding. These remain visible for policy review.

## Concept roles

The active qualified paths and build inventories follow `api.txt`, `moves.tsv`
and `tests.tsv`. Earlier counts and the staged proof fixtures under
`tm-assets/` record the prior contract and its Tastemaker release. The
`AnswerLocation` derives, indexed row-count limit, borrowed-key hash
decision, and deferred S1 and production integration remain tracked above.

At the revised role layout, the structural listing agrees with the real
table library, including each module-level operation. Three downstream
fit tests pass. The joined table nextest suite passes 14 of 15 tests, and
three doctests pass. The sole failing test is
`owned_and_borrowed_keys_match_the_raw_fx_hash`. The separate inline-key
equality, hashing and borrowed lookup test passes. All nine benchmark
operations report both N and 4N. Measure passes seven nextest tests and
one doctest. Both locked offline workspace builds pass.

The scoped Tastemaker check reports 88 findings across 11 rules for table
and 11 findings across five rules for measure. Both have zero suppressions
and zero findings from domain@0.2.0's layout and ownership rules. Strict
Clippy reports 20 scoped-field visibility findings in table and two in
measure, alongside the six existing workspace package-metadata findings.
The generated interface DAG retains 231 construction edges. Two earlier
profile reachability findings remain open for the later integrated work.

## Service workload coverage

The first build used per-concept modules for nine synthetic N/4N measurements and an isolated
four/five-cell allocation test. The replay refactor adds a normal dependency on `ryo_measure` and
passes the caller's kit through the production index builder. Package-owned replay and production
use the same point, `table.row_lookup.build`.

The target bench layout and fixture belong to [table spec §9.1](spec.md#91-domain-replay-example).
Each production service has a matching file under `benches/suites/` implementing the shared trait. Review the Django
capture, local correctness and timing comparison, and matching metered engine evidence separately
from the existing synthetic growth and heap receipts.

`table::schema::Shape` holds shared column data. The public operations
`table::service::{columns,column_number}` access it through a field visible to
the table concept. Strict Clippy consequently reports 21 scoped field
visibility findings in table, up from 20, alongside six workspace package
metadata findings. The released domain@0.2.0 ownership examples predate
the clarification that a schema describes data and its operations belong to
the responsible service. The current pattern and ownership skill record it.

## Worker ports and isolated suites

The table package passes the all-target, all-feature Cargo check with `RUSTFLAGS=-Dwarnings`.
Its native suite verifier executed 17 libtests, all 21 public contract cases, all 16 process-isolated allocation
cases, and the documented examples. A factory-created sender and receiver check renumbering and population.
The symbol-binding check verifies the provider's original storage and independently reads the bound words.
All four Django replays and all nine two-size growth cases ran through the default performance target.
The five assertion and measurement helper modules retain their original outer test names. A planted sixth
file at `tests/suites/table/contract/unlisted_sixth.rs` failed both the package inventory and the closed native
benchmark placement. The native check reported 52 separate production findings on this revision.

## Public listing and refusal formatting

On nightly-2026-08-01, the public listing and its matching rustdoc artifact pass B2. The accepted
primitive-slice hash contract includes the hand-written `Hash` implementation and both zerocopy
traits on `CellWord`. The comparator resolves `Instruments` by its defining Rust item. The error
derive now generates precisely the same `Display` and `Error` obligations. Four negative controls
removed or reassigned each obligation in the rustdoc input; each produced the missing trait and type.

The compiler sees the same public byte-array signatures for the named little-endian encodings.
The schema borrow stays private. The old and new compiled packages produced byte-identical
escaped column names, kind names and multiline alternate formatting. All ten refusal variants
have an exact text assertion, including a separate alternate-format regression. The recorded
point name on the typed label is `table.row_lookup.build`. The default Django replay confirmed
one call with 1,043 input and output rows.

The strict all-target, all-feature compiler check, all 55 nextest cases, doctests and the default
replay pass. Full scoped Tastemaker reports 23 findings on this revision (15 duplicate type names,
seven primitive integer representations and one empty text literal). Strict Clippy remains open
on scoped fields and the Cargo target wiring rule.

## Private storage and native tests

The index owns its ordered postings. Its reusable scatter cursors hold row ordinals and its
retained capacity counts table elements. Each file's dictionary stores run-word halves in the
original compact width. The public records keep their existing display of field names, contents
and ordering in both compact and pretty Debug output. A separately compiled caller compared
385 lines from the old and new packages across inline and heap row keys, dense and sparse
indexes, returned buffers and populated dictionaries. The outputs matched byte for byte.

A private native test also exercises the wide-key allocation's move into storage.
The package now runs 19 unit, 21 public contract and 16 isolated allocation tests, plus doctests.
The pinned public listing and strict all-target compiler check pass. The table's full Tastemaker
scan reports 15 duplicate-name findings and one empty UTF-8 fallback, with zero suppressed.
The remaining library Clippy findings concern the scoped fields of the five public const wire or
name types and the owned column spelling. The native tests retain their separately registered
contracts and allocations. Their declaration-only wiring is still subject to Clippy's inline
module policy.

## Compare package growth in one session

The registered `joined-build` check runs this command from `crates/ryo` on Linux:

```sh
bash scripts/compare-domain-growth.sh idiomatic-sh-ryo-table 72a3814935b0ef4d5d0ba42ae76327ac6ee98b94
```

Start in a clean checkout containing the reference commit and the locked Cargo dependencies. The script builds
the same named package bench in each worktree, pins both measurements to the first kernel-isolated CPU permitted by the process (or the first allowed CPU when none is isolated) and records both
revisions, executable hashes, toolchain and per-pair observations in the printed receipt directory.

Each of two blocks alternates seven pairs of independent processes; the starting arm reverses in the second block.
Each process takes a 31-sample Divan median at 256 and 1,024 inputs. A size regresses if all candidate costs exceed
all reference costs in both blocks. A higher 4N/N ratio alone can result from faster work at N.

For each operation, all fourteen candidate observations must show at most 2% more time per element at 4N than
at N. Exactly 2% qualifies. If every observation exceeds 2%, the operation misses. If only some observations exceed 2%,
it is inconclusive. Both outcomes block package qualification. The frozen-reference checks keep
their original thresholds.
A passing package comparison cannot establish the [engine release budgets](../../BUILD.md#2-success-criteria).
