# Table replay evidence

The reference binary was build 139's native aarch64 `vec` image. The original Ruff gate request selected 413 rules. The capture selected one real Django file, `django/db/models/query.py`, and pinned the process to one CPU. The engine read and parsed one file, evaluated 109 rule/source pairs and reported seven productive pairs. The first index was reached through `lit_rows_into → fact_list → build_column → Index::from_keys`. All seven observed probes were hits. The package correctness test checks a missing key separately.

## Run the table package

From `crates/ryo`, the following commands build only the table package and its dependencies.

```sh
cargo test --manifest-path tmp/Cargo.toml --locked -p idiomatic-sh-ryo-table
cargo bench --manifest-path tmp/Cargo.toml --locked -p idiomatic-sh-ryo-table --bench performance -- --list
cargo bench --manifest-path tmp/Cargo.toml --locked -p idiomatic-sh-ryo-table --bench performance -- --case table.row_lookup.build --samples 9
cargo bench --manifest-path tmp/Cargo.toml --locked -p idiomatic-sh-ryo-table --bench performance
```

The default bench runs four independently verified Django replays and the nine existing Divan N/4N growth cases. Each allocation test runs DHAT in an isolated child process. Use `cargo test --manifest-path tmp/Cargo.toml -p idiomatic-sh-ryo-table --test allocations -- allocation_at_the_inline_boundary --nocapture` to see the inline-key allocation counts and bytes.

Each sample prints a separate `CHECK` row for each requirement below. The seven captured probes hit existing keys. The missing-key proof runs in the package tests.

| Captured operation | Requirements |
| --- | --- |
| `table.row_lookup.build` | Posting count for every captured key, then the row ordinals in their recorded order. |
| `table.row_lookup.get` | Length of every borrowed reply, then its ordered row ordinals. |
| `table.row_key.from_cells` | Width of every grouping key, then its ordered cells. |
| `table.schema.column_number` | Successful name resolution, then the returned column ordinals. |

Use the case name with `--case` to reproduce one workload. A failed requirement leaves its sibling results visible. The default command also runs the independent N/4N measurements before it exits.

## Reproduce the capture

Use the restored gate inputs and its matching pack. `price.inputs("django", ...)` in the evidence repository's `next/build/one-engine/scripts/price.py` prepares the Ruff request with its imported rule sources. From the Ryo workspace root, run the following with the resulting request and the original reference image. The observer validates the image and source SHA-256 before reading the pinned image's aarch64 ABI in GDB.

```sh
python3 design/contracts/domain/table/capture.py "$VEC" languages/python/benchmarks/linters/ruff "$DJANGO_REQUEST" /tmp/django-index.bin --cpu 4
cmp /tmp/django-index.bin crates/domain/idiomatic-sh-ryo-table/tests/fixtures/row_lookup/django-index/django-index.bin
```

A second independent invocation reproduced the artifact byte for byte. The asset SHA-256 is `100f5384bbb8149ed27939e8ce8e23b1866792d8cd341d3bc11a3e55809a204f`. Both the input and the expected return values were read from the reference process. The first index contained 1,043 source ordinals, six distinct keys and seven subsequent real probes before destruction. The two remaining service captures each preserve the first 32 calls and their returns.

In the joined workspace, run `python3 design/contracts/domain/table/check_measure_trace.py` to verify the Ryo benchmark tool’s independently recorded adapter trace against this exact binary digest, point name, reference revision, number of keys and number of ordered postings. The manifest records one `table.row_lookup.build` call with `rows_in=1043` and `rows_out=1043`. The two names belong to the table operation. Omitting a zero-valued label differs from reporting zero. Each crate still runs its own package tests in isolation.

## Compare to the previous table implementation

From the Ryo workspace root, add a clean worktree at the parent implementation. The reference driver copies the candidate’s joined manifest and lockfile, the independent instrumentation package at `tools/instrumentation`, the Ryo runner at `crates/ryo/tools/benchmark`, and the same table fixtures and bench files. A bench-only shim surrounds the old three-argument index constructor with the same recording kit. The driver checks the names and bytes of all 27 reference production files against Git tree `b05e8dd9bfd599fcfa2d1194cefc849a56d23eaa`. The following commands use separate Cargo target directories and record all ten paired runs.

```sh
reports=$(mktemp -d)
candidate=$PWD
reference=$reports/reference
git worktree add --detach "$reference" 3f2ad67894218319cd068d90a570316ebc9529f8
python3 design/contracts/domain/table/reference_driver.py "$reference"
run_arm() {
  (cd "$2" && CARGO_TARGET_DIR="$reports/$1-target" taskset -c 4 cargo bench \
    --manifest-path tmp/Cargo.toml --locked -p idiomatic-sh-ryo-table \
    --bench performance -- --samples 9) > "$reports/$pair-$1.tsv"
}
for pair in $(seq 1 10); do
  if [ "$((pair % 2))" -eq 1 ]; then
    run_arm reference "$reference/crates/ryo" && run_arm candidate "$candidate" || exit 1
  else
    run_arm candidate "$candidate" && run_arm reference "$reference/crates/ryo" || exit 1
  fi
done
```

The comparison used candidate `14038428ee3d1109ba106493c9aa48725753f0df` and the frozen reference above. Both binaries were built from clean Cargo target directories and ran on CPU 4 on aarch64 Linux, alternating their order across ten pairs. Each arm produced 90 verified samples per case and 90 build-point records, each with one call and 1,043 rows in and out. Both arms verified every expected answer and used the same case-manifest SHA-256, `c9f5f2ee1dba2f5ba6f6b00af642b191de921ca5e8d2042de56139d14417f492`. Medians below show nanoseconds per captured sequence. The short cases are close to timer resolution.

| Case | Operations per sample | Reference wall | Candidate wall | Reference thread CPU | Candidate thread CPU |
| --- | ---: | ---: | ---: | ---: | ---: |
| Index build | 1 | 4,625 | 4,625 | 4,833 | 4,833 |
| All recorded index probes | 7 | 42 | 41 | 208 | 208.5 |
| Row-key construction | 32 | 84 | 104.5 | 291 | 292 |
| Schema column lookup | 32 | 291 | 292 | 459 | 479.5 |

A separate DHAT check prepared a 224-probe workload by repeating the seven captured probes 32 times. It executed the actual `GetReplay::run`, verified every full borrowed posting list, and observed zero newly allocated blocks and zero bytes inside the measured interval. The Divan lookup case borrows its prepared index so teardown occurs after the sample.

The full release performance targets apply to the integrated executable on the pinned projects. At integration the store and execution workers must construct their index builders with the root-selected kit, preserve findings, and provide the applicable collector outputs from the shared profiling contract. [Profiling contract](../../profiling.md)

## Single-iterator builder

The reference-driver commands above also apply to production revision `b8e8fcb658d6e7f17e000c878001feb215c8791c`. The adapter calls the original callback constructor for generated keys and the original owned-vector constructor for the cold capture. All 27 reference production files and the Django manifest and payload are byte-identical to their pins. Both arms verified the four cases over ten alternating pairs of nine samples, including exactly one build point with 1,043 keys and 1,043 postings per sample. Their median wall and thread CPU times in nanoseconds were identical at the available timer resolution.

| Captured sequence | Reference wall | New wall | Reference thread CPU | New thread CPU |
| --- | ---: | ---: | ---: | ---: |
| One cold index build | 4,792 | 4,792 | 5,000 | 5,000 |
| Seven ordered-postings probes | 42 | 42 | 209 | 209 |
| 32 row-key constructions | 84 | 84 | 292 | 292 |
| 32 schema lookups | 292 | 292 | 500 | 500 |

A separate external consumer compared the previous PR head `3f9eeda9a646a7bcd0f6c1425d74d03b252e180b` with `b8e8fcb658` using the same 1,043 captured keys. It timed the whole warm caller, including preparing the input, building with `Off`, borrowing the first key's posting list and returning the index buffers. The streamed trial supplied a borrowed slice iterator, or the corresponding row callback on the previous implementation. The owned trial allocated and filled an independent vector **inside** the timing interval before transferring it to each implementation. Neither trial adds operations to the historical capture.

| Input to a warm worker | Previous wall ns | New wall ns | Previous thread CPU ns | New thread CPU ns | Median paired wall change (middle 50%) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Streamed | 4,018.7 | 4,019.4 | 4,020.2 | 4,020.2 | −0.08% (−0.62% to +0.15%) |
| Independently allocated vector | 4,020.7 | 4,153.8 | 4,019.4 | 4,154.1 | +2.97% (+2.29% to +4.77%) |

The external caller used optimized builds on aarch64 Linux, CPU 4. Each process warmed its spare 128 times, then took nine samples of 512 builds. Ten alternating process pairs provided 90 samples per arm and input. The warm owned path copies keys into the worker's existing allocation. Stream keys directly when the caller has no other need for a vector. The cold owned path on the pinned toolchain takes over the supplied vector, which the adjacent pointer test verifies. Isolated DHAT tests show that cold generated input requires exactly one additional key allocation over cold owned input, for both dense and sparse postings. Warm builds allocate zero bytes for either input once the caller has supplied it.


## Constructor-injected index builder

At production revision `55978c8393`, the worker constructs `IndexBuilder::new(instruments)` once. Every call to `build(keys, spare)` uses that worker’s instruments. Key preparation remains outside the postings span and inside the timed replay call. An interrupted key iterator opens no span. A successful empty build reports both named counts as zero.

On aarch64 Linux, the four Django cases ran in ten rounds of nine samples per binary on CPU 4. The immediate predecessor was `e46af8ca02` and the frozen source was `3f2ad67894`. The candidate and immediate predecessor alternated first and last. The reference driver verified all 27 frozen production files. Every binary reproduced the same fixture digest, ordered results and 90 build points with 1,043 input keys and 1,043 output postings.

| Captured sequence | Frozen wall / CPU (ns) | Previous wall / CPU (ns) | Injected wall / CPU (ns) |
| --- | ---: | ---: | ---: |
| One cold index build | 4,937.5 / 5,125 | 4,875 / 5,083 | 4,875 / 5,084 |
| Seven index probes | 42 / 209 | 41 / 208 | 42 / 209 |
| 32 row-key constructions | 125 / 292 | 125 / 292 | 125 / 292 |
| 32 schema lookups | 292 / 459 | 291.5 / 459 | 292 / 459 |

An external optimized Rust caller warmed its spare, then built 256 indexes with `Off` from the same 1,043 captured keys. Each iteration supplied the keys, borrowed and checked a posting, and recycled the index. Callgrind 3.24.0 counted 7,445,738 instructions on the previous streamed path and 7,442,410 with injection. With an independent vector allocated inside each iteration it counted 7,690,216 and 7,687,912 respectively. The package’s isolated DHAT test also verifies that constructing the zero-sized `IndexBuilder<Off>` and building on warmed buffers both allocate zero blocks. These measurements cover the table package. Whole-engine cost and root-to-worker propagation are due at integration work order .26.

## Sparse index and schema construction

The dense and composite builds each receive the original 256 or 1,024 keys. They exercise different index representations at both sizes. The previous sparse implementation sorted a key and row number per input row. The replacement records a four-byte predecessor per row and writes each posting list once, in source order. Schema construction adopts the exact-sized input column array. An overreserved input shrinks to its used length. Cloning a schema still shares the columns.

Two independently initialized blocks on CPU 4 each alternated seven candidate/reference pairs with 31 Divan samples per size. The reference used table revision `72a3814935`. Both blocks used the then-current 0% scaling limit. The [current package limit](build-notes.md#compare-package-growth-in-one-session) applies to subsequent runs. Six of the nine candidate subjects met that timing requirement in both blocks. The ranges below are changes in cost per element from 256 to 1,024 inputs. Three subjects remain inconclusive, so the package does not qualify for a baseline.

| Subject | First block | Confirmation |
| --- | ---: | ---: |
| Schema construction | −73.34% to −70.40% | −73.51% to −69.99% |
| Index construction | −6.11% to −2.26% | −6.55% to −3.04% |
| Schema clone | −0.84% to +3.03% | −0.41% to +5.56% |
| Index lookup | −2.00% to +1.18% | −2.89% to −2.00% |
| Inline key | −2.98% to +0.02% | −0.71% to +0.09% |

On the same aarch64 host, Callgrind counted retired guest instructions in optimized external callers. Over 65 builds at each size, the previous sparse index took 238.53 and 266.62 instructions per row. The new one took 125.52 and 123.97. An entire exact-sized schema construction took 129 instructions at either size with input preparation and destruction outside the interval. The previous constructor took 1,259 and 3,567 instructions. A separate 100 repetitions of each original inner loop measured schema cloning at 22.09 and 22.02 instructions per clone, word translation at 15.08 and 15.02 per lookup, dense index probes at 31.09 and 31.02 per probe, and inline keys at 143.14 and 143.03 per row. Each loop performs the full 256 or 1,024 operations. These counts explain the workload independently of its wall-time result.

Sharing the owned array adds 16 bytes of live heap per independently constructed schema. A nonempty schema retains one additional allocation and a handle shrinks from 16 bytes to 8. An empty schema retains a single allocation of 32 bytes, previously 16. Collecting and holding all 32 captured Django schemas and checking their original names/ordinals used 3,872 bytes in 157 blocks, previously 3,616 in 125. Construction peaked at 3,872 versus 3,712 bytes. One three-column schema retained 124 bytes with either an exact input or a 65,536-slot input, previously 108 in both cases. Clones allocated zero bytes in every case. The whole-engine one-worker memory gate remains an integration measurement.

Ten alternating pairs of nine samples per implementation replayed the same Django capture. All 720 results matched, and every build reported 1,043 input rows and 1,043 output rows. Median thread CPU times in nanoseconds, reference to candidate, were 4,875 to 4,875 for the build, 208 to 208 for seven probes, 292 to 292 for 32 row keys, and 458 to 417 for 32 schema lookups.

## Repeated column lookup in wide schemas

A schema retains its declarations in source order. At widths below 192, lookup scans them directly. Independent trials with 256 distinct Django `get_` spellings and 256 distinct `_id` spellings found that sorted lookup still cost 5–7% more at width 160, was within 4% at 176, and saved 9–11% at 192 and 17–18% at 208. These synthetic schemas use real spellings. The immutable Django trace itself has 32 records with widths 2–7 and one lookup per reconstructed schema.

The crossover experiment took the first distinct matching identifiers in sorted Python-file order from Django revision `36b5f39d9372147f0e758f590e35ee2b2bc317dd`. For each truncated name family, an external caller validated the ordinal of every name on five complete passes, then timed 100 complete passes in eight process pairs with alternating program order on CPU 0. Warm sorted-versus-linear median differences were:

| Width | `get_` names | `_id` names |
| ---: | ---: | ---: |
| 160 | +7.45% | +4.83% |
| 176 | −1.13% | −3.42% |
| 192 | −9.53% | −11.08% |
| 208 | −17.74% | −16.72% |

Wide schemas start with the same linear scan. Each expensive lookup contributes its comparison count beyond the estimated binary-search depth. Once these savings cover estimated sorting work, readers share a single sorted array of four-byte source ordinals. Names stay in their original allocations. Source ordinal breaks ties between identical names, preserving the first match. Lookup compares UTF-8 spellings without normalization. The unit test exercises late lookups from concurrent readers, first duplicates, an absent name, an empty spelling, and composed and decomposed Unicode.

On the aarch64 runner the 32 real shapes retained 3,872 bytes, exactly as on the preceding public candidate. The median for those 32 lookups was 417 ns on both. An empty shape and a three-column shape still added one 32-byte allocation at construction. Each newly constructed wide shape added one 48-byte allocation over that candidate. A first missing seven-byte name allocated seven bytes for its error at every width on both versions. At 256 and 1,024 columns the first miss took 233→234 ns and 709→712 ns. Cloning allocated nothing.

The signed `shape/columns` trial reuses a prepared shape across samples and always asks for its final name, so the medians measure warm indexed lookup. Each of the eight blocks ran both size orderings on the reference, preceding public candidate and indexed candidate, for 48 native Divan invocations with 31 samples per size. Across eight alternating order blocks with the frozen release-profile reference, its median fell 83.0% at 256 and 88.1% at 1,024. An independent caller included index creation when timing all late queries against a fresh shape. The tenth late lookup at width 256 allocated 1,024 bytes. The twelfth at width 1,024 allocated 4,096 bytes. The promoting lookup itself took about 1.9 µs and 6.7 µs at these widths. A caller that stops there pays the sort and never uses it. At width 256 a run of eight lookups cost about 2% more per lookup before the promotion. Across sixteen such queries, mean cost per lookup fell from 590 to 458 ns and from 2,312 to 1,990 ns respectively. Repeated lookups of all 256 Django-derived names saved 27% on the `get_` set and 30% on the `_id` set compared to the frozen reference. A separate synthetic set sharing both prefix and suffix saved 77.5%. The captured Django schemas never use the index. Its measured benefit applies to the wide repeated workloads tested here. Whole-engine memory qualification remains at G2.

The first full paired package run of this change observed six of nine targets, zero reference regressions and zero target misses. `shape/clone`, `column_index/build` and `inline_key/of` were inconclusive. The mandatory check returned 1 and the package baseline remains open.

For the two inconclusive key operations, a separate optimized caller ran the exact benchmark bodies 100 times under Callgrind at each size. Each index iteration builds one dense index on distinct row ordinals and one sparse index on distinct hashes of adjacent word pairs. The frozen implementation used 273.64→300.72 guest instructions per outer input at 256→1,024. The candidate used 159.68→157.07. Simulated L1 data misses rose from 0.21 to 2.47 per input as its working set grew. Median native cost was 9.109→8.605 ns per input on the candidate and 14.889→16.680 ns on the reference. The inline-key case makes, borrows, compares and hashes one two-word row without allocating. Both binaries executed 141.137→141.034 guest instructions per row. Their median native costs were 5.246→5.207 ns and 5.207→5.207 ns, respectively. Instruction counts describe the work and leave the signed time results unchanged.
