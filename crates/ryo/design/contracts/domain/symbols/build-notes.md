# Symbols implementation evidence

The two production ports are `Intern` and `Lookup`. Dictionary state, identifiers and byte views live
in the concept's `types.rs`. Local service functions perform layering, seeding, freezing, sharing and
clearing. The layer stores a frozen prefix, contiguous spelling bytes, exclusive ends and an index of
ordinary slots. Reserving a spelling bypasses that index. Incoming bytes are hashed once per intern.

## Django capture

The pinned inputs and their hashes are in the crate's `tests/fixtures/intern/django-words/case.toml`.
Capture on AArch64 with the certified build-139 image, the build-139 Ruff pack and the recorded Django
request. Set `PACK` to the pack root and `VEC` to the build-139 executable. Set `DJANGO_REQUEST` to the
413-rule request, with its root pointing at the pinned Django checkout. Run from the repository root.

```bash
jq '.files = ["django/db/models/query.py"] | .query_modules = null' "$DJANGO_REQUEST" > /tmp/django-symbols.json
SYMBOLS_CAPTURE=/tmp/django-words.bin taskset -c 4 gdb -q -batch \
  -x crates/ryo/design/contracts/domain/symbols/capture-reference.gdb \
  --args "$VEC" "$PACK" /tmp/django-symbols.json /tmp/django-findings.json
sha256sum /tmp/django-words.bin
```

The capture begins with 306 base words and 1,170 file words, followed by 11,075 calls with their
reference-returned IDs. The lookup workload restores the first 9,347 calls, then checks `Lookup::find`
on the longest consecutive hit sequence (1,218 calls). Its operation selection is derived from genuine
intern hits in the reference capture. Each replay verifies all returned IDs outside the timed interval.

## Local proof

The package benchmarks use the Ryo runner at `crates/ryo/tools/benchmark` through the symbols manifest's dev dependency.
The shipped library has only the hashbrown and rustc-hash dependencies. Intern and lookup run on each symbol; their
isolated cases time one block of genuine operations. The caller enclosing those operations owns the whole-program
instrumentation span. The package's frozen payload and signed public interface survive this tooling migration unchanged. The external fit probe calls the public functions in `intern::service` and `lookup::service`; the earlier probe still referred to inherent dictionary methods already absent from the signed API.

The symbols package passes the strict compiler and Clippy checks for all targets and features,
the pinned public API comparison, 24 unit cases, four contract cases, the allocation case and both
doctests. Full scoped Tastemaker reports zero findings and zero suppressions. Its external Rust
module registries keep contract and allocator cases in distinct native executables.

From the symbols crate, run `cargo test --locked --offline` and `cargo bench --locked --offline --bench performance`.
Cargo resolves the symbols manifest to the checked-in `crates/ryo/tmp/Cargo.lock`. The default benchmark verifies both Django replays,
then runs the 16 paired Divan growth checks at 256 and 1,024 words using spellings from the same capture.
Append `-- --case symbols.intern` or `-- --case symbols.lookup` to replay one workload,
`-- --samples 3` to replay both, or `-- --sample-count 3` to run growth alone.
The allocation test checks zero blocks and bytes at both sizes after warming and clearing a dictionary.

Cargo runs the external `fit` integration target during the ordinary symbols package test.
The design dossier links to that same packaged Rust source for stub validation.
The external tests exercise the public service calls and reserved IDs. The compact capacity case models
the two integer-conversion boundaries locally without allocating over four billion entries.

On AArch64, each optimized binary ran on CPU 4 with the same fixture. Ten rotating,
interleaved samples per binary produced these median thread CPU times per complete batch.
The previous PR version was `015f035ce6`. The candidate was `90f673a0e`, built with
Rust 1.100.0 in a separate target directory.

| Operation | Build 139 | Previous PR | Candidate |
|---|---:|---:|---:|
| Intern 11,075 captured spellings | 236.31 µs | 216.33 µs | 213.19 µs |
| Look up 1,218 existing spellings | 20.90 µs | 19.60 µs | 20.17 µs |

The reference used the build-139 `facts::service::intern` and `FileWords`. For the read-only comparison its
intern-hit path returns the existing ID without changing the dictionary. This is a package comparison.
The integrated CPU, heap and instruction gates require the joined engine.

## Shared worker spellings

`shared_spelling_bytes_survive_independent_workers` checks addresses in the original, seed and shared
snapshot. The workers append different bytes under the same next ID, clear independently, and retain
the original IDs and reserved slots through 32 further freezes. A subsequent write starts a fresh
packed suffix, and unchanged workers return their cached snapshots.

`retained_snapshot_runs_advance_by_size_class` keeps 1,024 versions alive and checks ordinary and
reserved answers after later writes. The test counts 4,608 slots indexed across its nine size-class
transitions. Unaffected indexes retain their original addresses. Comparing 256 and 1,024 retained
versions measures the full append/share sequence with distinct spellings in original Django order.

`workers_share_one_index_at_the_common_seed_boundary` takes a 1,023-slot seed built from
one-slot snapshots. Sixteen independent workers each publish eight private edits. The first
continues existing runs. The remaining fifteen retain the same seed index across every publication.
All sixteen share original spelling addresses and keep private edits invisible to their siblings. The `shared_seed_workers` growth case measures the first seed normalization
and all 128 publications together, with seed construction outside the timed interval.
`successive_single_child_layers_keep_the_parent_indexes` checks 1,024 successive first children,
alternating `layer` and `seeded`, retain byte identity and never trigger seed normalization. The
`single_child_layers` growth case retains each generation after one distinct Django addition.
A different seed with multiple children can incur a separate normalization. A repeatedly branching
lineage can therefore pay once per distinct branching ancestor. The `share` case prices one uncached
share over a packed seed and a writable suffix.

Five Divan samples per size measured these batch times, in microseconds. Both builds used the
same benchmark source. The single-share case takes one snapshot at each size. The shared-seed
case uses N−1 seed slots and performs 128 private publications at both sizes. The single-child
case starts with the same 256-slot seed and adds N generations. Preparation and retained
snapshot destruction run outside the interval.

| Workload | Previous, N=256 | Candidate, N=256 | Previous, 4N=1,024 | Candidate, 4N=1,024 |
|---|---:|---:|---:|---:|
| One uncached share | 1.145 | 0.032 | 3.208 | 0.024 |
| Retain every snapshot in one worker | 136.300 | 79.120 | 4,282.000 | 339.200 |
| 16 workers sharing one seed | 276.000 | 41.080 | 1,193.000 | 71.830 |
| One child per worker generation | 897.100 | 87.910 | 9,978.000 | 360.000 |

## Tooling migration replay comparison

The original symbols PR at `7eb67d82f6` and the migrated candidate at `ff8f3ac7df` each ran 42 samples per operation.
Both release binaries used the same toolchain, one pinned CPU and the same Django manifest
(`bbbd499dde5b7f88634c9ea84b818a3cdc5a2a363254ee9bad2a8b037b1de92b`). Two batches of 21 samples ran in
baseline, candidate, candidate, baseline order. Each sample restored the captured initial state and verified all returned IDs.

| Operation | Historical runner median thread CPU | Migrated runner median thread CPU |
| --- | ---: | ---: |
| 11,075 intern calls | 196,375 ns | 194,437.5 ns |
| 1,218 lookups | 18,520.5 ns | 17,834 ns |

These numbers describe the two isolated workloads on this machine. The shipped dictionary implementation was
byte-identical. The linked application retains its own whole-program performance contract.
