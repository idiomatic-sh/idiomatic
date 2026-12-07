# Gate: hot data stays in the store: Technical Requirements

## 0. Beads

<table>
<tr><th>Bead</th><th>What it tracks</th><th>State</th></tr>
<tr>
<td>ryo-fmx3.1.13.23.4.116</td>
<td>make &quot;hot data is never copied outside the store&quot; enforced, not promised</td>
<td>closed</td>
</tr>
<tr>
<td>ryo-fmx3.1.13.23.4.117</td>
<td>the G1 and G3 gate scripts (<code>price-root-split.py</code> per-crate split,
<code>price-malloc-calls.py</code>)</td>
<td>closed</td>
</tr>
<tr>
<td>ryo-fmx3.1.13.23.4.129</td>
<td>the per-crate instruction split maps new crates by file path from moves.tsv</td>
<td>closed</td>
</tr>
</table>

## 1. Purpose

PATTERN.md §6.8 keeps cells in the store. The injected factory makes the private worker store owned by FileBuffers.
Callers use buffer operations or a borrowed reader and Copy cursor. Source checks, read counts and paired performance
measurements verify distinct parts of this rule. G1–G6 enter BUILD.md's single landing verdict.

G1 and G3 use the paired checks in gate-repair.md.

## 2. Scope

<table>
<tr><th>In</th><th>Out</th></tr>
<tr>
<td>The six gate lines G1 to G6, where and how each is measured, and what each catches</td>
<td>Layers 2 to 4, gated where they already run (table below)</td>
</tr>
</table>

| Layer | Gate |
|---|---|
| 2 | BUILD.md B2 extracts the public API and runs checks/listing-diff.py; require empty diff. |
| 3 | Use the pinned build-139 product checker and tm-entries.md §6b/6c for no-cell-copies and test-only-features. |
| 4 | Run named tests in build/ports/landing/package-tests.py's workspaces. Require actual passes, zero exceptions. |

## 3. Definitions

<table>
<tr><th>Term</th><th>Meaning</th></tr>
<tr>
<td>Build 139</td>
<td>The frozen reference build, commit 2a207464c; its images are <code>$REFERENCE_IMAGES</code>
(<code>/workspaces/ryo-reference-images/2a207464c</code>, revision <code>$REFERENCE_REVISION</code>), proved by their
<code>SHA256SUMS</code> as <code>short-check.sh</code> does (gate-repair.md section 5).</td>
</tr>
<tr>
<td>Build under test</td>
<td>Images built by <code>one-engine/scripts/build.sh REV OUTDIR</code> (gate-repair.md section 1, through
<code>ports/images.sh</code>).</td>
</tr>
<tr>
<td>Arm</td>
<td>One side of a paired run: <code>old</code> (build 139) or <code>entry</code> (the build under test).</td>
</tr>
<tr><td>Ir</td><td>Instructions executed, as counted by Callgrind (exclusive Ir: in the function itself).</td></tr>
<tr><td>Pass</td><td>One observation of one arm. Each arm runs PRICE_PASSES times (default 3).</td></tr>
<tr>
<td>Noise floor</td>
<td>A cell's measured run-to-run spread on build 139 (gate-outcome.md &quot;The rule&quot;).</td>
</tr>
<tr>
<td>Release image</td>
<td>A default build: <code>tm</code>, <code>vec</code>, <code>vec_ts</code>, <code>vec_rust</code> and the release
<code>ryo</code>.</td>
</tr>
<tr>
<td><code>$KEY</code></td>
<td>A key of <code>build/ports/gate-paths.conf</code>. Scripts are under <code>build/</code> in the evidence
repository.</td>
</tr>
</table>

Every figure is paired: the build under test and build 139 are measured in the same run.

## 4. Context

G1–G3 use paired measurements. G4–G6 check the candidate and their positive controls.

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| None: it measures built images | Callgrind, `nm`, `cargo` | BUILD.md's one gate | landing |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

The composition every release image uses (domain/measure; real tools are adapters in `ryo_profile`, see profiling.md):

Domain/measure owns Instruments and its enter, leave and outcome methods.
Plain benchmark images pass InstrumentsOff from the SDK re-export. The shared runner imports Instruments from measure
for its generic bound (benchmarks/spec.md §3).

## 6. Requirements

<table>
<tr><th>ID</th><th>Line</th><th>Requirement</th><th>Verified by (workloads; procedure in section 8)</th></tr>
<tr>
<td>REQ-NOCOPY-01 (G1)</td>
<td>Instructions per crate and in total</td>
<td>No crate of at least <strong>1%</strong> of build 139's total on that bench (<code>std</code> excepted), and no
total, MUST exceed build 139 by more than <strong>+0.2%</strong> Ir; a smaller crate is judged only inside the
total.</td>
<td>fastapi, dagster (Python), hono (TypeScript), ripgrep (Rust), root (Tastemaker on this repository)</td>
</tr>
<tr>
<td>REQ-NOCOPY-02 (G2)</td>
<td>Peak requested heap</td>
<td>heap1 and heap10 within own NF on eight corpora and root replay.</td>
<td>§8.2</td>
</tr>
<tr>
<td>REQ-NOCOPY-03 (G3)</td>
<td>Allocator calls per bench</td>
<td>No workload MUST exceed build 139's count by more than <strong>+0.5%</strong>.</td>
<td>As G1</td>
</tr>
<tr>
<td>REQ-NOCOPY-04 (G4)</td>
<td>No test-only code in a release image</td>
<td>An image MUST hold 0 symbols matching <code>Crossings</code>, <code>CountingStore</code> or <code>dhat</code>.</td>
<td><code>tm</code>, <code>vec</code>, <code>vec_ts</code>, <code>vec_rust</code></td>
</tr>
<tr>
<td>REQ-NOCOPY-05 (G5)</td>
<td>No real measuring tool in a release image</td>
<td>A binary MUST hold 0 symbols matching
<code>ryo_profile</code>, <code>idiomatic_sh_ryo_profile</code>, <code>profile_tools</code>,
<code>InstrumentsOnAdapter</code>, <code>InstrumentsClockAdapter</code>, <code>InstrumentsRunCountersAdapter</code>
or <code>RecordingInstruments</code>;
its <code>main</code> passes <code>InstrumentsOff</code>.</td>
<td><code>ryo</code>, <code>tm</code>, <code>vec</code>, <code>vec_ts</code>, <code>vec_rust</code></td>
</tr>
<tr>
<td>REQ-NOCOPY-06 (G6)</td>
<td>An install of idiomatic-sh-ryo builds and installs <code>ryo</code> only and compiles no profiling tool crate;
<code>ryo-profile</code> is built from the repository's tools</td>
<td>The normal dependency tree of <code>idiomatic-sh-ryo</code> MUST list no <code>idiomatic-sh-ryo-profile</code> (nor
crabgrind, perf-event2, tracing-chrome, dhat), no source file of the package MUST name <code>ryo_profile</code>,
<code>target/release/ryo</code> MUST hold no adapter symbol, and the package MUST have no profiling feature (its one
binary is <code>ryo</code>).</td>
<td>The command line package's manifest, sources and <code>ryo</code> binary; the profiler package's
<code>ryo-profile</code> (the planted case)</td>
</tr>
</table>

## 7. Behaviour

```gherkin
Feature: The no-copy gate
  Scenario: A crate's instructions grow past the bar
    Given a crate that is at least 1% of build 139's total Ir on a bench
    When the median of its passes is more than 0.2% above build 139's median
    Then price-root-split.py exits 1 and the landing fails

  Scenario: A small crate moves
    Given a crate below 1% of build 139's total, or std
    When its Ir moves by any amount
    Then std is listed "total only", other small crates "below floor", and both count in total

  Scenario: Allocator calls grow
    When the build under test makes more than 0.5% more allocator calls than build 139
    Then price-malloc-calls.py exits 1

  Scenario: A test recorder or real tool reaches a release image
    Given a release image holding a symbol matching the G4 or G5 pattern
    When nm --defined-only is grepped for that pattern
    Then the count is not 0 and the gate fails

  Scenario: The profiling binary is the planted case for G6
    When the tools profiler is built separately and runs the pinned README command
    Then its normal dependencies include the profile crate and its diagnostics contain METER rows
```

## 8. Performance

Run the following definitions together in Bash from the clean candidate checkout. Before pricing, complete the
benchmark runner repairs, the build-139 SDK replay equivalence probe and self-calibration in gate-outcome §8.1.
Root here is SDK manifest replay on both arms, with matched workers, equal logical inputs, arm-specific argv and
byte-equal receipts. Independently
price live Root against both matched 139 Ir and the absolute ceiling in gate-outcome §8.3 at SDK migration.

### 8.1 G1: instructions per crate

Set E to the evidence build directory, TREE to the candidate root, C to contracts, and REV to the full revision.
Use one new nine-character revision tag. Both image bundles must contain the corresponding SDK replay.
The repaired runner must reject every receipt differing from the oracle on every pass, including fastapi at b7a8b240b;
remove the historical exception and unequal-findings override before use.

```bash
set -eu -o pipefail
TREE=$PWD
E=/workspaces/ryo-poc-evidence/next/build
C=$E/ports/stage2/contracts
REV=$(git rev-parse HEAD)
TAG=${REV:0:9}
export GATE_CONFIG=${REPLAY_GATE_CONFIG:?verified timing config with reference replay bundle}
source "$E/ports/gate-paths.sh"
OUTDIR="$TARGET_ROOT/gate-$TAG"
RUN="$E/one-engine/runs/price-line/$TAG"
test ! -e "$RUN"
test ! -e "$OUTDIR"
S="$E/one-engine/scripts"
bash "$S/build.sh" "$REV" "$OUTDIR"
test "$(cat "$OUTDIR/revision")" = "$REV"
test "$(cat "$REFERENCE_IMAGES/revision")" = "$REFERENCE_REVISION"
for bundle in "$REFERENCE_IMAGES" "$OUTDIR"; do (cd "$bundle" && sha256sum --strict -c SHA256SUMS); done
```

Expect the built revision and OK for every image. The three alternating passes per arm use a fixed locked request
directory. Two single 139 fastapi passes differed by 0.109% in total (nc117pin/fastapi/CRATE-SPLIT.md:43).
Generate the map from the intended moves. Both splitting modes must verify its digest, and map check must give
equal totals with zero unplaced and ambiguous Ir for every arm/pass. Then judge files mode. Summary Ir comes from
Callgrind summary with exclusive-sum fallback. Compare medians, for total and each qualifying group.

```bash
price_g1() (
  set -eu
  cd "$E"
  unset PRICE_ALLOW_UNEQUAL PRICE_CRATE_MAP PRICE_MAP_CHECK PRICE_BY_CRATE PRICE_BASE_IMAGES
  export GATE_CONFIG="$E/join-split/gate-paths-1cpu.conf"
  export PRICE_BASE_IMAGES="$REFERENCE_IMAGES" TIP_TREE="$TREE"
  export TIP_PYTHON_PACK="$TREE/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff"
  export PRICE_COMPARE_TAG="$TAG" PRICE_ARMS=old,entry PRICE_PASSES=3 PRICE_CRATE_BY=files
  python3 ports/stage2/contracts/checks/crate-map-from-moves.py
  python3 "$S/price-line-run.py" "$REV" "$OUTDIR" cg fastapi dagster hono ripgrep root
  for PROJECT in fastapi dagster hono ripgrep root; do
    for arm in old entry; do
      for sub in '' /pass-2 /pass-3; do
        pass="$RUN/$PROJECT/$arm$sub"
        test "$(cat "$pass/cpus")" = 4
        test -s "$pass/cg.verified"
        test -s "$pass/trace.cg"
        test ! -e "$pass/known-difference.txt"
        test ! -e "$pass/UNEQUAL-ALLOWED"
        test ! -e "$pass/cg.unequal-findings"
      done
    done
    MECH_PROJECT="$PROJECT" PRICE_MAP_CHECK=1 python3 "$S/price-root-split.py" "$TAG"
    MECH_PROJECT="$PROJECT" PRICE_BY_CRATE=1 python3 "$S/price-root-split.py" "$TAG"
  done
)
```

Expect MAP CHECK PASS, CRATE and TOTAL per project. Total and non-std groups with at least 1% reference share
must stay within +0.2% Ir; left-behind and smaller groups count only in total. Unplaced Ir fails the map check.
The separate S1 139 self-run must reproduce within 0.05%. Fastapi's spike remains invalid until S1 passes.

### 8.2 G2: peak memory

Use the locked gate_window function from gate-outcome §8.1, with matched replay floor and candidate windows.
Exit 0 passes G2, 1 fails, 2 requires a fresh window. RSS remains informational.

### 8.3 G3: allocator calls

Use the G1 traces. Sum external calls into the allocator entry points using price-malloc-calls.py, excluding
allocator-to-allocator edges. Require positive counts in every trace. The mallctl lookup is only for heap observation.
Each median total must be within +0.5% of 139. build/ports/gate-plants/plant-7-nocopy.sh case b adds 200,000 calls and
must exit 1.

```bash
price_g3() (
  set -eu
  for PROJECT in fastapi dagster hono ripgrep root; do
    python3 "$S/price-malloc-calls.py" "$TAG" "$PROJECT"
  done
)
```

Expect PASSES and MALLOC totals per project and exit 0.

### 8.4 G4: test-only code

Build the release CLI and both benchmark image groups at REV in the same checkout. The store has no feature.
Each store test target owns a private LocalInstruments recorder and its assertions over store points.
Every crate’s tests and probes cover its own behavior or listing, with locally owned inputs and mocks of external
traits. No crate exports test code, consumes another crate’s test code or inputs, or has a Cargo feature for tests.
Require
scan_crossings_equal_the_cells_read (3N) and cross_file_crossings_equal_the_cells_read (4N), zero owned reads and
the independent dhat allocation tests.

```bash
image_dir=$(mktemp -d)
product=crates/ryo/Cargo.toml
cargo build --manifest-path "$product" -p idiomatic-sh-ryo --release --bins --locked --offline --target-dir target
bash crates/tastemaker/benchmarks/project/live/images.sh "$REV" "$image_dir" \
  tm vec vec_ts vec_rust vec_metered vec_ts_metered vec_rust_metered
# Use the plain files actually priced when checking release symbols and paired behavior.
for binary in tm vec vec_ts vec_rust; do cp "$OUTDIR/$binary" "$image_dir/$binary"; done
# Check the release CLI and all plain benchmark images.
symbols() { python3 "$C/benchmarks/verify.py" symbols "$image_dir" target/release/ryo; }
```

Retain the priced bundle manifest with the symbol and clock receipts.
Expect the release executable and all seven images. The symbol verifier must read nonempty tables from each plain
binary and reject the complete G4/G5 patterns. Verify the profile dependency of each metered target and run its
language-specific fixture against its plain twin. Require identical receipts and actual METER and diagnostic clocks
from each metered twin. Optimized adapter symbols are corroborating evidence.

### 8.5 G5: real measuring tools

Require successful symbol extraction and a nonempty symbol table from each required plain image before matching.
Use the symbols function for G4/G5. The benchmark verifier creates its own Python E722, Rust and TypeScript inputs
and checks clocks on the corresponding plain and metered image pairs.

```bash
clocks() { python3 "$C/benchmarks/verify.py" clocks "$image_dir" .; }
```

Expect exit zero: byte-equal findings, preserved live counters, zero plain clock placeholders and no plain METER,
actual metered phase readings and METER rows. Compare fresh diagnostic 139/candidate phases per profiling.md §8.1.
Keep diagnostic images outside timed gates.

### 8.6 G6: an install of idiomatic-sh-ryo

From the candidate root run the fresh install and positive profiler control in this function.

```bash
install_g6() (
  set -eu -o pipefail
  w=$(mktemp -d)
  cli=crates/ryo/crates/edges/idiomatic-sh-ryo
  pkg=idiomatic-sh-ryo
  tools=tools/Cargo.toml
  forbidden='^(idiomatic-sh-ryo-profile|idiomatic-sh-profile-tools|crabgrind|perf-event2|tracing-chrome|dhat)$'
  cargo metadata --manifest-path "$product" --offline --locked --no-deps --format-version 1 > "$w/meta"
  jq -e --arg p "$pkg" '[.packages[]|select(.name==$p)]|length==1 and
    (.[0]|([.targets[]|select(.kind|index("bin"))|.name]==["ryo"]) and
    ([.features|keys[]|select(test("profil"))]|length==0))' "$w/meta"
  cargo tree --manifest-path "$product" --offline --locked -p "$pkg" -e normal,build --prefix none > "$w/tree"
  awk '{print $1}' "$w/tree" > "$w/names"
  if grep -Ex "$forbidden" "$w/names"; then exit 1; fi
  test -d "$cli/src" && test -f "$cli/Cargo.toml"
  python3 - "$cli" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1])
files = [p/'Cargo.toml', *(p/'src').rglob('*.rs')]
assert len(files) > 1
assert all(b'ryo_profile' not in f.read_bytes() and b'idiomatic-sh-ryo-profile' not in f.read_bytes() for f in files)
PY
  CARGO_COLOR=never CARGO_TARGET_DIR="$w/target" \
    cargo install --locked --offline --path "$cli" --root "$w/install" -vv 2>"$w/build"
  test "$(ls -A "$w/install/bin")" = ryo
  awk '$1=="Compiling"{print $2}' "$w/build" > "$w/compiled"
  grep -Fx "$pkg" "$w/compiled"
  if grep -Ex "$forbidden" "$w/compiled"; then exit 1; fi
  cargo tree --manifest-path "$tools" --offline --locked -p idiomatic-sh-ryo-profiler -e normal --prefix none > "$w/t"
  grep '^idiomatic-sh-ryo-profile ' "$w/t"
  cargo build --manifest-path "$tools" --offline --locked -p idiomatic-sh-ryo-profiler --release --bins
  cargo test --manifest-path "$tools" --offline --locked -p idiomatic-sh-ryo-profiler --release --test profile
)
```

Expect only bin/ryo installed, no forbidden package compiled, profiler dependency present and real METER output in
the pinned README integration tests.

<table>
<tr><th>Line</th><th>Catches</th></tr>
<tr>
<td>G1</td>
<td>A copy that costs instructions in a crate (a column copied in a kernel shows in <code>ryo_operators</code>), and a
lost inlining when a reader or cursor stops being static.</td>
</tr>
<tr><td>G2</td><td>A copy kept alive (a retained column, a hand-over unpacked twice).</td></tr>
<tr><td>G3</td><td>A copy that allocates, even when it is cheap in instructions.</td></tr>
<tr><td>Outside measured bars</td><td>Require source checker plants before claiming indexed-refill coverage.</td></tr>
</table>

Plant a preallocated buffer indexed write from a cursor read, directly and through a local. Require both detections
and a passing allowed store-fill control. Counts alone cannot detect copying the once-read word. Extend b1/d until
those controls distinguish the writes.

After the prerequisites above and the gate_window definition, run the following once from TREE. Receipts retained
in the log and referenced arm directories identify revision, workload and pass. Fail on the first missing or failed
row. A no-verdict run withholds PASS, with all its receipts retained.

```bash
landing_nocopy() (
  set -eu -o pipefail
  : > "$OUTDIR/nocopy.tsv"
  for pair in G1:price_g1 G2:gate_window G3:price_g3 G4:symbols G5:clocks G6:install_g6; do
    row=${pair%:*}
    fn=${pair#*:}
    args=()
    if [[ $row == G2 ]]; then args=("$OUTDIR" "$REV"); fi
    set +e
    (set -eu -o pipefail; "$fn" "${args[@]}") > "$OUTDIR/$row.log" 2>&1
    status=$?
    set -e
    printf '%s\t%s\t%s\t%s\t%s\n' "$row" "$status" "$REV" "$RUN" "$image_dir" >> "$OUTDIR/nocopy.tsv"
    if ((status)); then cat "$OUTDIR/$row.log"; exit "$status"; fi
  done
  test "$(wc -l < "$OUTDIR/nocopy.tsv")" -eq 6
)
landing_nocopy
```

Expect six zero-status records only after all checks exit zero. A missing row or nonzero exit leaves the landing
incomplete.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| each release image's `main` | `InstrumentsOff` (`I: Instruments`) | `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| Build 139 phase-diagnostic / --timings; withdrawn draft profile feature | Separate tools/profiler package (D5). |

## 10. Decisions

<table>
<tr><th>#</th><th>Decision</th><th>Outcome</th><th>State</th><th>Why</th></tr>
<tr>
<td>1</td>
<td>Where each bench's request and findings sit</td>
<td>one fixed folder, <code>&lt;ryo-tm-map&gt;/price-line-request</code>, the same in every run and both arms, under a
lock</td>
<td>Made</td>
<td>a random temporary name made two passes of build 139 differ by +0.97% in <code>std</code></td>
</tr>
<tr>
<td>2</td>
<td>CPU set</td>
<td>every run pinned to <code>PRICE_CPUS</code>; a pair with differing or unrecorded sets is refused</td>
<td>Made</td>
<td>6 against 10 CPUs is +14% instructions on build 139</td>
</tr>
<tr>
<td>3</td>
<td>Passes</td>
<td><code>PRICE_PASSES</code> (default 3) per arm, arms alternated, the median compared</td>
<td>Made</td>
<td>two single passes of build 139 spread 0.109% in total (nc117pin/fastapi/CRATE-SPLIT.md:43)</td>
</tr>
<tr>
<td>4</td>
<td>Crate floor</td>
<td>the +0.2% bar applies only to a crate of at least 1% of build 139's total</td>
<td>Made</td>
<td>two passes of build 139 move small crates by up to 11%</td>
</tr>
<tr>
<td>5</td>
<td><code>std</code></td>
<td>judged only inside the total</td>
<td>Made</td>
<td>not our crate; moves ±1.9% between passes of build 139</td>
</tr>
</table>

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Indexed refill | Tastemaker | Both indexed-write plants and allowed store fill must pass their respective checks. |
| Root replay | benchmarks | Runner repairs, reference receipts and replay self-floors precede G1–G3. |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](QA-DOCS.md#current-review-evidence)

[How to record this review](REVIEW-CHECKLIST.md#accepted-feedback-review).
