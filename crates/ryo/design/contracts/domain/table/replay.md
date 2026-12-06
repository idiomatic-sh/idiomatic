# Table replay evidence

The reference binary was build 139's native aarch64 `vec` image. The original Ruff gate request selected 413 rules. The capture selected one real Django file, `django/db/models/query.py`, and pinned the process to one CPU. The engine read and parsed one file, evaluated 109 rule/source pairs and reported seven productive pairs. The first index was reached through `lit_rows_into → fact_list → build_column → Index::from_keys`. All seven observed probes were hits. The package correctness test checks a missing key separately.

## Run the table package

From `crates/ryo`, the following commands build only the table package and its dependencies.

```sh
cargo test --manifest-path joined/Cargo.toml --locked -p idiomatic-sh-ryo-table
cargo bench --manifest-path joined/Cargo.toml --locked -p idiomatic-sh-ryo-table --bench performance -- --list
cargo bench --manifest-path joined/Cargo.toml --locked -p idiomatic-sh-ryo-table --bench performance -- --case table.row_lookup.build --samples 9
cargo bench --manifest-path joined/Cargo.toml --locked -p idiomatic-sh-ryo-table --bench performance
```

The default bench runs four independently verified Django replays and the nine existing Divan N/4N growth cases. Each allocation test runs DHAT in an isolated child process. Use `cargo test --manifest-path joined/Cargo.toml -p idiomatic-sh-ryo-table --test allocations -- allocation_at_the_inline_boundary --nocapture` to see the inline-key allocation counts and bytes.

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
    --manifest-path joined/Cargo.toml --locked -p idiomatic-sh-ryo-table \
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

The full release performance targets apply to the integrated executable on the pinned projects. At integration the actual store and execution callers must forward the root kit into this build, preserve findings, and provide the applicable collector outputs from the shared profiling contract. [Profiling contract](../../profiling.md)
