# Tree on the fastest Python fork

The package comparison uses the unstructured walk in the fastest retained Python linter fork, `5e10c3cbd`, and the pinned Django `django/db/models/query.py` (SHA-256 `3a3a1b115c2ce3d5f9d0dd3fc9fe8c5d08ca68d061c9c7eefa6fee74b4120b0c`). Its original `languages/python/benchmarks/vec/bench.rs` constructs the reusable tree, calls the Python walk with empty relation needs, then finishes it at lines 395–405 and 642–652.

An independent native caller compiled from that fork and configured for Py310 produced 32,279 answer records. The complete ordered stream matched the build-139 observation byte for byte (SHA-256 `4d111c7d1d1f0cb51ea0870fa67565fe25c22756562825090b4c029427ee99a2`). It contains 32,275 elements, 11,350 nodes, three properties, no diagnostics and no embedded segments. The observed public behavior agrees on this input. The original fork has different classification and embedded-tree machinery. The corresponding native contract tests exercise those cases separately.

## Reproduce the comparison

Use a clean checkout of `5e10c3cbd`, the pinned Rust toolchain and a quiet isolated CPU. Run from the root of the candidate:

```sh
scratch=$(mktemp -d)
git worktree add --detach "$scratch/original" 5e10c3cbd
flock "${RYO_BUILD_LOCK:?set RYO_BUILD_LOCK to the shared build lock}" cargo +1.100.0 bench --manifest-path crates/ryo/tmp/Cargo.toml --locked --offline -p idiomatic-sh-ryo-replay --bench archive -- compare-python \
  "$scratch/original" 9 "$scratch/target"
```

Each arm decodes the same frozen input before timing. A file write replays the 43,629 observed parser calls and finishes the tree. The read then visits all 32,275 elements in original order and consumes kind, field, parent, span, kind posting count, child count and optional decoded spelling length. Both implementations returned checksum `15454442248093045923` on every run. These package measurements exclude Python parsing, I/O, whole-language indexing, classification and application scheduling.

The independent processes run original/current/current/original, each with one cold file followed by seven measured warm files. The race-free standalone heap observer runs separately for each arm, with the same inputs and call boundaries. Its retained and peak bytes include only allocations since decoded input preparation.

| Warm observation | Original fastest fork | Initial tree | Corrected tree, repeated timing |
| --- | ---: | ---: | ---: |
| Write median thread CPU | 578,958 ns | 754,667 ns | 571,355 ns |
| Write median wall | 579,191 ns | 754,921 ns | 571,566 ns |
| Read median thread CPU | 244,750 ns | 247,271 ns | 248,771 ns |
| Read median wall | 244,981 ns | 247,669 ns | 248,960 ns |
| Allocation requests per file | 31 | 27 | 27 |
| Allocated bytes per file | 2,368,048 | 4,227,712 | 1,590,080 |
| Retained after file | 1,590,482 B | 1,852,658 B | 1,590,514 B |
| Peak | 2,774,610 B | 3,966,706 B | 2,385,650 B |

The original arm paired with the initial prototype measured 581,021 ns for writes and 249,875 ns for reads. The 30% writer loss came from carrying wide optional text and child ranges per token, checking all lazy indexes for every write and appending each final token to every column separately. Compact child positions and sparse decoded text removed 2,637,632 bytes of warm allocation traffic. Restricting cache invalidation to observable reader boundaries then reduced the paired writer medians from 746,833 ns to 682,500 ns. Appending the known segment-sized columns in order reduced that median to 563,354 ns against 590,022 ns on the original. The separate independently timed result above was 1.3% faster on writes and 1.6% slower on reads. All timing repetitions used the same immutable input. These samples do not establish a speedup for the complete Python application.

The separate build-139 allocation check preserves its producer’s original keyed observations: 256 elements required 16 allocations, and 1,024 required 20. The original tab-separated transcript had SHA-256 `87a6427cd5e648ce66ea105ac36a05616a5803d0738c04f18d23c184928332ad`. The case manifest authenticates the same two rows in TOML.

The four independently timed blocks ran in this order on CPU 9, with seven warm samples per block. The median thread-CPU write/read pairs in nanoseconds were original 579,875/244,834, current 570,542/246,167, current 574,125/252,958, original 578,625/244,750. The read medians changed direction between this experiment and the earlier pair. No package-specific tolerance was applied.

The earlier package layout at `672f2f39e2` produced a second independent run on CPU 9. Median write/read thread CPU by seven-file block was original 573,792/244,625 ns, current 565,042/246,958 ns, current 576,333/251,375 ns and original 580,291/244,625 ns. Across both blocks the current writer cost 569,791 ns versus 578,980 ns (−1.59%) and the current reads cost 246,959 ns versus 244,625 ns (+0.95%). The checksum and all four warm heap figures matched the prior independently timed run.

The package at `b46ee35347` uses the parent and ordinal already assigned by the parser to place pending tokens. It retains one placement record per element. Warm thread-CPU medians across the two original and two current processes are below. The last operation runs independently after the seven-read and writer timings. It checks every parent and zero-based child ordinal visited by the original Python fixture's `children_laws` traversal, for 32,274 actual child links per walk. All four processes passed; the two current block medians for that traversal were 96,542 and 85,375 ns and the two original medians were 119,250 and 118,292 ns.

| Warm operation or heap counter | Original fastest fork | Current package |
| --- | ---: | ---: |
| Write the file | 576,750 ns | 484,251 ns |
| Seven reads over the file | 244,813 ns | 246,271 ns |
| Validate all child placements | 118,938 ns | 87,396 ns |
| Allocation requests per file | 31 | 25 |
| Allocated bytes per file | 2,368,048 | 1,313,632 |
| Retained after file | 1,590,482 B | 1,590,514 B |
| Peak | 2,774,610 B | 2,247,410 B |

All arms matched each of the three recorded node properties, rejected the absent property, and preserved the seven-read checksum. The b139 operation comparisons below also exercise isolated reads.

## File traversal and finding locations, 8 December

The package at `eddb930ea6` keeps parents and ordinals in two contiguous columns. Both the individual reads and the complete child traversal use these same columns. A file records its latest implied position separately from earlier marks in source order. Queries after that mark immediately return No, while arbitrary earlier queries search the sparse marks. The latest-position state adds eight inline bytes per tree on aarch64 and the first implied position needs no heap allocation.

The archive command above also checks the tree part of finding emission in build 139 (`executor/src/finish/answer.rs`). For each recorded position it tests the own-file bound, excludes implied elements and consumes the source span. On Django all 32,275 positions qualify. Both arms must return an independently computed span checksum, `1631047694116219342`. Neither parsing nor downstream finding formatting is inside that timer.

| Thread CPU, median of 14 warm files per arm | Fastest Python fork | Current tree |
| --- | ---: | ---: |
| Write 43,629 parser events and finish | 587,417 ns | 500,354 ns |
| Seven native reads at each element | 248,625 ns | 246,688 ns |
| Check 32,274 child placements | 122,958 ns | 95,375 ns |
| Resolve eligible finding spans | 70,917 ns | 50,250 ns |

The original/current/current/original write medians by block were 576,375 / 498,292 / 501,667 / 600,208 ns. The seven-read medians were 244,583 / 246,667 / 248,667 / 252,292 ns. The independent heap run counted 31 → 25 requests, 2,368,048 → 1,313,632 bytes allocated, 1,590,482 → 1,590,514 bytes retained and 2,774,610 → 2,247,410 peak bytes.

A separate correctness control used the genuine build-139 HTML adapter, which emits implied nodes for omitted elements. The retained Django admin change-list template produced 430 elements, three implied nodes and 205 decoded spellings. The original and current span projection agreed at every position, with median cost 2.009 → 1.274 ns per position. The 26-element custom admin template yielded 2.028 → 1.333 ns. The original adapter also produced 83-element and 37-element marked documents and a 45-element recovery document with no implied nodes. All three agreed on eligible spans, order, and excluded positions.

## Per-operation qualification against build 139

This second comparison prices the 41 work-order operations independently. From the repository root, choose a fresh scratch directory and use the same quiet CPU for both arms.

```sh
scratch=$(mktemp -d)
flock "${RYO_BUILD_LOCK:?set RYO_BUILD_LOCK to the shared build lock}" cargo +1.100.0 bench --manifest-path crates/ryo/tmp/Cargo.toml --locked --offline -p idiomatic-sh-ryo-replay --bench archive -- build "$scratch/build139"
flock "${RYO_BUILD_LOCK:?set RYO_BUILD_LOCK to the shared build lock}" taskset -c 9 cargo +1.100.0 bench --offline --locked --manifest-path crates/ryo/tmp/Cargo.toml -p idiomatic-sh-ryo-tree --bench performance -- --compare-growth "$scratch/build139/performance"
```

The driver exports the full immutable code at `2a207464cebad3f30235abc5c9276de4bc6a1e9e`. The only added observation bridge counts the original private diagnostic iterator used by the old relation filler, excluding its downstream row publication. The old executor's start/end indexes are built and borrowed through the original `FileVersion` and `Index` and the timed probes consume each list's count. Both arms open the root and write the same kind codes, fields and offsets.

Build 139 initialized a fresh `FindingCoordinates::default()` on entering each file (`executor/src/check_session.rs:1432`) and filled the starts only on the first in-range lookup. The `next_file` subject prices entering empty files without querying a position. The `place_of` subject spans the complete nonempty-file lifetime, including first fill and all later requests up to EOF. The current locator retains the line-vector allocation across files. The old code's separate map of per-file coordinates in `locate_closed` belongs to a different, interleaved caller and is excluded.

The shared stock worker uses the original Divan registrations and frozen native sampling windows at 256 and 1,024 calls, then runs two counterbalanced blocks of seven pairs. The signed brief calls for flat per-element cost and comparison against the independently built reference. No performance/tree budget has been registered.

For this production tree, all 123 reference comparisons passed. The additional diagnostic asking whether all 14 candidate observations were non-positive found 32/41 such operations and nine with mixed observations. None was positive throughout. Across the seven pairs in each block, 40/41 operations had non-positive median paired growth in both blocks. For `locate/place_of`, candidate paired medians were +0.73% and +0.46%, with measurements on both sides of zero. The median prices taken separately at the two sizes were 9.875 → 9.805 and 9.906 → 9.824 ns per placed offset. A median of paired changes can differ from the change between two marginal medians. In the control running the frozen program on both arms, its own paired medians rose by 10.88% and 10.67% for this operation. The candidate closes most of that size effect. These measurements leave the sign of its residual change unresolved.

An independent aarch64 Callgrind control counted the same public file operation at both sizes. Each arm first verified every answer for the repeated two-byte line, including EOF. The timed caller then used the same query loop and file transition as its corresponding Divan registration. With 32 additional warm files, the current caller executed 101.129 → 101.032 instructions per placed offset (−0.096%). Build 139 executed 222.426 → 232.550 (+4.552%). Each of the three 32-file differences across 1, 33, 65 and 97 visits returned the same instruction counts. Whole-process counts between 33 and 65 visits independently agreed. The current worker locates adjacent lines without repeating a binary search. The native clock results above remain the record of elapsed cost.
