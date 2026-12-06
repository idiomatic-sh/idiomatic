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
`--sample-count 3` mode runs 16 paired Divan growth checks at N=256 and 4N=1,024 using the captured spellings.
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
