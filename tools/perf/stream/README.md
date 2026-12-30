# stream

The standalone `stream_pack` executable runs **51 JSON Vacuum rules** and **five ESLint JSON rules** through the same event executor. It emits canonical findings without constructing a file-wide syntax tree. The production engine and release build are unchanged.

## From a pack to byte spans

1. `compiler/build.py` reads the benchmark manifest, shared modules and rule sources. The offline compiler in `compiler/lower.rs` binds the real Ryo planner to the JSON provider. It writes flat typed clauses. The runtime has no dependency on the product walker, matcher or decision DAG.
2. `examples/pack/normalize.rs` resolves slots, turns upward constraints into downward paths and recognizes symmetric sibling comparisons. `plan.rs` and `routing.rs` share path prefixes, following the [YFilter approach](https://yfilter.cs.berkeley.edu/doc/yfilter-tods-2003.pdf). The compiler indexes exact values, forwards results through single positive edges and schedules a dependent action when a required child succeeds.
3. [The scanner](src/outbound/events/adapters/json.rs) feeds [the JSON adapter](examples/pack/json.rs). The adapter supplies syntax kinds, fields, source ranges and requested facts from a 64 KiB input window. `values.rs` interns requested expressions bottom-up. It merges adjacent array segments of equal length and orders object entries by key and original position. A hash match always requires equal bytes. An inner expression is represented by a stable ID in the parent.
4. `service.rs` keeps a stack of open scopes. `evidence.rs` stores only counts, spans and columns that a consumer needs. Absence becomes known at close. Later declarations can cancel earlier candidate findings. A sibling comparison reads the index as it stood before the current sibling began. `names.rs` spills older records to an anonymous file after 256 KiB and drops the file when the sequence closes.
5. `blocks.rs` and `publication.rs` resolve nested comment scopes, including directives whose indentation depends on the next physical code line. The journal spills provisional records after 256 KiB. A rejected document publishes nothing.
6. `ordered.rs` sorts up to 32,768 committed spans per worker in a batch. The merge compares JSON decimal delimiters and formats complete lines at the final writer. Timings include sorting, temporary I/O and serialization.

This is a benchmark for the plans exercised here. A document stays on one worker. The executor takes a shared file manifest and a precompiled pack. The reference runner also prepares the pack and computes result digests. Discovery, SDK integration and cache replay remain outside the experiment.

**Memory limits.** The input window and journal thresholds are independent of the source length. Peak RSS still depends on the largest token, depth, distinct keys, object width during expression comparison, unresolved projections, join sets, duplicate witnesses, suppression groups and merge metadata. Temporary storage grows with spilled names and findings. The measurements establish no universal bound.

## Code map for the next experiment

Start with [the executable](examples/stream_pack.rs). [Program::compile](examples/pack/plan.rs) builds one immutable program per pack. Each file has a [Session](examples/pack/service.rs). Follow the call from `json::run` to `Session::enter` and `Session::leave`. The [routes](examples/pack/routing.rs) select actions during the parse. [Inbox::seal](examples/pack/evidence.rs) settles counts, negation and joins. [Publication](examples/pack/publication.rs) and the [journal](src/outbound/findings/adapters/journal.rs) own the file transaction. Only accepted files contribute to the [ordered output](examples/pack/ordered.rs).

For example, an object can declare a type, omit an example and occur before the document declares its OpenAPI version. Closing the object settles what was missing. Only the required projection and the unresolved guard need to outlive that scope. A late syntax error discards the transaction.

The current parser knows each parent before its contents. Extending the same program to a grammar that determines parentage late requires proving when attachments, speculative effects and forward references become final. This benchmark establishes no performance result for those grammars.

## Reproduce both packs

Run at the repository root on Linux with Bash, Python 3.11 or newer, jq, GNU time, util-linux and a populated Rust dependency cache. Set `repo` to a clean checkout of [the GitHub REST API descriptions](https://github.com/github/rest-api-description/tree/969698b2f8d0d511d3ed208a3868d0772d4f5df6). The two full JSONL files for each comparison require several GB of temporary storage. Select an available CPU for one worker.

```bash
set -euo pipefail
export LC_ALL=C
root=$PWD
repo=/workspaces/corpora/github-rest-api-description
out=$(mktemp -d)
cpu=3
workers=1
export CARGO_TARGET_DIR="$root/target"
proof=tools/perf/stream/Cargo.toml
python3 tools/perf/stream/compiler/build.py --check "$out/pack.json"
packs=projects/ryo/crates/languages/providers/adapters/json/benchmarks/linters
python3 tools/perf/stream/compiler/build.py --check --pack "$packs/vacuum" "$out/vacuum.json"
cargo test --locked --offline --manifest-path "$proof" --all-targets
cargo clippy --locked --offline --manifest-path "$proof" --all-targets -- -D warnings
cargo build --locked --offline --profile dev-release --manifest-path "$proof" --example stream_pack
cargo build --offline --profile dev-release --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --bin e2e-shootout
tm check tools/perf/stream
tm validate
tree="$root/target/dev-release/e2e-shootout"
stream="$root/target/dev-release/examples/stream_pack"
taskset -c "$cpu" python3 tools/perf/stream/compiler/verify.py "$tree" "$stream" "$out/vacuum.json" "$out/pack.json"
for mode in json json-vacuum; do
  plan="$out/pack.json"
  count=5
  if [[ $mode == json-vacuum ]]; then
    plan="$out/vacuum.json"
    count=51
  fi
  args=(--mode "$mode" --repo-root "$repo" --workers "$workers")
  "$tree" "${args[@]}" --print-workload | jq -r '.[0].files[]' | sort > "$out/paths"
  sha256sum "$out/paths"
  /usr/bin/time -f '%U %S %e %M' taskset -c "$cpu" "$tree" "${args[@]}" \
    --files-list "$out/paths" --dump-jsonl "$out/reference" > "$out/summary"
  (
    cd "$repo"
    /usr/bin/time -f '%U %S %e %M' taskset -c "$cpu" "$stream" "$plan" \
      "$out/accepted" "$out/refused" < "$out/paths" > "$out/candidate"
  )
  cmp "$out/reference" "$out/candidate"
  cmp "$out/paths" <(sort "$out/accepted" "$out/refused")
  cmp <(jq -r '.refused_files[]' "$out/summary" | sort) <(sort "$out/refused")
  jq -e --argjson count "$count" '.rules_loaded == $count and .files_selected == .files_listed' "$out/summary"
  wc -l "$out/paths" "$out/refused" "$out/candidate"
  sha256sum "$out/reference" "$out/candidate"
done
```

For ten workers choose ten available CPUs and set `workers=10`. Each worker owns one document transaction. The shared writer orders completed records independently of worker completion order. The two path ledgers are unordered. Discard the batch on a nonzero process exit. To profile, repeat the full manifest with `perf record -F 499 -e cpu-clock:u` and compare the resulting rows again.

The replay driver runs all checked-in cases and additional adversarial documents. It compares complete canonical bytes and both file ledgers. It also checks the owner rule against the expected spans in every fixture. It includes late root guards, forward references, duplicate witnesses, multiple conflict spans under one anchor, array order, duplicate object keys, line breaks, mixed comment placement, nested suppression and trailing syntax rejection.

## Original full-pack measurements

These measurements come from the prototype before extraction into this standalone directory. The table records the original comparison. Rebuilding the reference from a different revision can change its results. The sorted input manifest has SHA-256 `07771fbb24c7e0a106a925991fd1bbee47c3f9898f8ba8814ea478942d765a95`.

Both packs produced byte-identical ordered findings on all 206 GitHub REST API description files, totaling 6,999,287,273 source bytes. All files were accepted. Vacuum produced 31,350,011 rows and ESLint JSON produced 32,640,021. Each pack ran separately on the same manifest.

| Pack | Run | Workers | Tree CPU s | Stream CPU s | Tree wall s | Stream wall s | Tree RSS MB | Stream RSS MB | Tree MB/s | Stream MB/s |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| ESLint JSON | A | 1 | 80.48 | 64.27 | 80.54 | 64.30 | 219.00 | 6.86 | 86.9 | 108.9 |
| ESLint JSON | B | 1 | 80.89 | 73.77 | 82.78 | 75.70 | 218.99 | 6.77 | 84.6 | 92.5 |
| Vacuum | A | 1 | 78.64 | 81.81 | 79.43 | 85.06 | 276.60 | 24.22 | 88.1 | 82.3 |
| Vacuum | B | 1 | 90.25 | 89.16 | 91.23 | 92.34 | 276.70 | 24.11 | 76.7 | 75.8 |
| ESLint JSON | B | 10 | 98.17 | 137.68 | 75.01 | 20.47 | 444.65 | 37.73 | 93.3 | 341.9 |
| Vacuum | B | 10 | 74.72 | 171.06 | 58.18 | 27.51 | 830.16 | 122.34 | 120.3 | 254.4 |

These are fresh `dev-release` processes on a shared ARM64 host with the OS page cache intact. CPU includes user and system time, RSS uses decimal MB, and throughput divides source bytes by wall time. In run A the tree and stream ran together on CPUs 4 and 3. Run B switched the assignments after a JSONC directive fix. The manifest contained only ordinary JSON. Ten-worker processes ran separately on CPUs 0–9 in run B. Worker counts apply to document evaluation. Merging and writing canonical rows take additional time.

The production scheduler limits concurrent source bytes to 96 MiB. The manifest includes 66 inputs larger than 48 MiB, accounting for 69% of source bytes. At most one of those can hold a permit at a time. The prototype reads bounded windows and assigns entire documents to independent workers. It still merges the final ordered runs on one thread. This difference in scheduling affects the ten-worker comparison.

On a separate Vacuum replay, the first 40 manifest entries between 8 and 12 decimal MB totaled 434,499,489 bytes. All worker counts matched 2,214,583 rows. In two runs per worker count, mean CPU rose from 5.47 to 6.27 seconds between one and ten workers. Mean wall time fell from 5.98 to 0.98 seconds. The 15% CPU increase on this subset is much smaller than the 92% increase between the stream runs on the full manifest. File size and host contention need separate controls.

The tree computes two result digests on these inputs. Feeding the canonical bytes twice to the same SHA-256 library took 4.03 CPU seconds for Vacuum and 3.84 for ESLint JSON. This estimates the extra byte-processing cost. It omits reads and the original emission order. The table contains raw process times. The initial unpaired stream run for Vacuum took 183.81 CPU seconds before sharing more routes, fusing positive chains and delaying work until a required child matched.

Separate full-manifest `perf record` profiles of the run A build attributed 18.47% of Vacuum user samples to the scanner and 27.93% to entering scopes, iterating route targets and dispatching buckets combined. ESLint JSON spent 25.23% in the scanner and 10.88% in scope entry. The next CPU experiment should replace per-event route iteration with transitions compiled for each active path and field. It must preserve the lifetime of each destination for delayed findings.

All 12 synthetic JSON workloads from the repository torture fixtures matched the tree, including every missing reference span. An initial Swagger security replay crossed the 6.5× threshold at 6.84× wall time for 4× the input. Repeating each of five sizes 12 times in alternating order gave 2.70×, 3.12× and 3.66× median wall ratios for fourfold increases through 16,384 entries. The original outlier remains unexplained. These replays time complete processes. The production torture gate subtracts binding and compilation time and runs separately.

At one and ten workers, the replay driver matched the tree on 221 inputs, 3 refusals and 558 findings. VS Code matched all 143,133 findings and 77 refusals at both worker counts. On `ghec.deref.json`, Heaptrack measured 317,360 allocation calls and a 15.73 MB peak heap for Vacuum. The full-pack executable had 1,380,192 bytes of `.text` in that build.

**Pessimistic take.** The one-worker memory reduction repeated for both packs. The two Vacuum CPU comparisons changed sign. ESLint JSON used less CPU in both runs, with a smaller margin after accounting for hashing. Ten workers used considerably more aggregate CPU on the stream. The fourfold cold wall-time goal remains open. A matched runner needs identical pack preparation, result accounting and output sinks. The prototype still retains live state. One object with 1,048,576 distinct 190-byte names and a duplicate peaked at 58.05 MB. The same number of keys in groups of 32 used 4.24 MB. A chain of 16,384 nested objects with arrays needed 67.07 MB. None of these measurements establishes a 200 MB ceiling on arbitrary input.
