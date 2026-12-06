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

From `crates/ryo`, run `cargo test --locked -p idiomatic-sh-ryo-symbols` and the two registered replay
cases with `cargo bench --locked -p idiomatic-sh-ryo-symbols --bench performance -- --samples 3`.
Use `--case symbols.intern` or `--case symbols.lookup` to run one. The separate
`--sample-count 3` mode runs 13 paired Divan growth checks at N=256 and 4N=1,024 using the captured spellings.
The allocation test checks zero blocks and bytes at both sizes after warming and clearing a dictionary.

In a diagnostic comparison, both builds used optimized code, one worker on CPU 4, the same fixture and
the same runner. Ten alternating pairs produced these median thread CPU readings per complete batch.

| Operation | Build 139 | Refactored symbols |
|---|---:|---:|
| Intern 11,075 captured spellings | 240.19 µs | 219.27 µs |
| Look up 1,218 existing spellings | 21.63 µs | 20.35 µs |

The reference used the build-139 `facts::service::intern` and `FileWords`. For the read-only comparison its
intern-hit path returns the existing ID without changing the dictionary. This is a package comparison.
The integrated CPU, heap and instruction gates require the joined engine.


## Shared worker spellings

`shared_spelling_bytes_survive_independent_workers` checks addresses in the original, seed and shared
snapshot. The workers append different bytes under the same next ID, clear independently, and retain
the original IDs and reserved slots through 32 further freezes. A share retains the same packed byte buffers. A subsequent write starts a fresh packed suffix,
and the earlier snapshots keep independent contents. Repeated shares of the same state reuse a
cached snapshot. A newly appended suffix consolidates only trailing runs in its size class or
smaller. There are at most 32 immutable runs; a single share can still consolidate the full prefix
at a size-class transition. Already-consolidated entries reuse their saved hashes.

`retained_snapshot_runs_advance_by_size_class` keeps 1,024 versions alive and checks ordinary and
reserved answers after further writes. Indexes outside each consolidation retain their original
addresses. The test counts 5,632 slots across all consolidations. The `retained_shares` growth case
times distinct Django spellings with every intermediate snapshot retained. The `share` case prices
one uncached share after preparing a worker with both a seed and a writable suffix.
