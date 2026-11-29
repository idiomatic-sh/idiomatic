# Table spike C2: U1 FAIL and K2 FAIL by the acceptance (counts below build 139 on both benches; fastapi crates and peak memory over their bars)

NOT TESTED variant_c_17: the 17 ids of spike-c.md, places unchanged (native_get .. distinct_interp)
NOT TESTED probe_keys_type: Exec::probe and its 7 callees keep keys: &[u64] (mechanisms.md M7); the store's lent &[CellWord] reaches them through words_of (decision 1)
NOT TESTED knock_set: knock's right-key hash set (antijoin_kernel.rs:185) is unchanged
RESULT U1: FAIL
RESULT K2: FAIL
BRANCH: claude/spike-table-port
CPUS 4,5,6,7,8,9
BASE: /workspaces/ryo-reference-images/2a207464c/vec sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d
SPIKE-C: /workspaces/idiomatic-target/ryo-spike-table/img-c/vec sha256 910ce71b8ffa89373fd7c1a031aa4e93349ed9f8aee61c80c948dfc2158fd81d rev d98af47df8637031d793c7ef54a67c4df391d2fa
SPIKE-K2: /workspaces/idiomatic-target/ryo-spike-table/img-k2/vec sha256 681ecbd396fab1f0cd7bd2103616669c609d0d18bd074369b209022e2b2d3c9b rev 2592428c08d8e0149e5bbb7d9c8be5458ab8d37f
CRATE_MAP /workspaces/ryo-poc-evidence/next/build/one-engine/runs/price-line/sc2-crate-map.tsv sha256 7befd79ed8021db3d574a028ad2cbf35916b172c4ad99baa0eb88f6deabbc01e
INPUTS fastapi root=/workspaces/ryo-poc-evidence/next/build/corpora/fastapi/root/fastapi-8322a4445a3b25acd9b26b61192571b2d92f9bcd
INPUTS django root=/workspaces/ryo-poc-evidence/next/build/corpora/django/root/django-36b5f39d9372147f0e758f590e35ee2b2bc317dd
INPUTS pandas root=/workspaces/ryo-poc-evidence/next/build/corpora/pandas/root/pandas-366ccdfcd8ed1e5543bfb6d4ee0c9bc519898670
INPUTS dagster root=/workspaces/ryo-poc-evidence/next/build/corpora/dagster/root/dagster-176cae912b6531813f718d44bb7f2a1e06aed52f
PASSES sc2-c fastapi old=20314129053,20298716192,20315614302 entry=20293993213,20277741597,20281838218
PASSES sc2-c dagster old=160489608636,160537875125,160483813597 entry=160126050333,159806795485,160081429018
PASSES sc2-k2 fastapi old=20317069167,20305369338,20300308094 entry=20275134524,20270661086,20267481526
PASSES sc2-k2 dagster old=160710049772,160473997173,160488753863 entry=159823114401,160096184671,159915811299
COUNT C fastapi b139=20314129053 spike=20281838218 delta=-0.159% crates=FAIL
COUNT C dagster b139=160489608636 spike=160081429018 delta=-0.254% crates=PASS
COUNT K2 fastapi b139=20305369338 spike=20270661086 delta=-0.171% crates=FAIL
COUNT K2 dagster b139=160488753863 spike=159915811299 delta=-0.357% crates=PASS
SPREAD C fastapi b139=0.083% spike=0.080%
SPREAD C dagster b139=0.034% spike=0.200%
SPREAD K2 fastapi b139=0.083% spike=0.038%
SPREAD K2 dagster b139=0.147% spike=0.171%
PEAK C fastapi b139=648.234 spike=635.934 delta=-1.898%
PEAK C dagster b139=1189.109 spike=1201.504 delta=+1.042%
PEAK K2 fastapi b139=646.027 spike=652.254 delta=+0.964%
PEAK K2 dagster b139=1186.586 spike=1201.137 delta=+1.226%
COMMAND GATE c: bash /workspaces/ryo-poc-evidence/next/build/ports/wait-timing-window.sh spike-table && flock /workspaces/.tm-full.lock flock -s /workspaces/.quiet.lock env TIP_PYTHON_PACK=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c-5a3556d2/crates/ryo/languages/python/benchmarks/linters/ruff ONE_PATH_IMAGES=/workspaces/idiomatic-target/ryo-spike-table/img-c taskset -c 4-9 python3 -IB /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price.py gate sc2-c django pandas fastapi dagster cases
COMMAND GATE k2: bash /workspaces/ryo-poc-evidence/next/build/ports/wait-timing-window.sh spike-table && flock /workspaces/.tm-full.lock flock -s /workspaces/.quiet.lock env TIP_PYTHON_PACK=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c-5a3556d2/crates/ryo/languages/python/benchmarks/linters/ruff ONE_PATH_IMAGES=/workspaces/idiomatic-target/ryo-spike-table/img-k2 taskset -c 4-9 python3 -IB /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price.py gate sc2-k2 django pandas fastapi dagster cases
COMMAND PEAK c: bash /workspaces/ryo-poc-evidence/next/build/ports/wait-timing-window.sh spike-table && env TIP_PYTHON_PACK=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c-5a3556d2/crates/ryo/languages/python/benchmarks/linters/ruff ONE_PATH_IMAGES=/workspaces/idiomatic-target/ryo-spike-table/img-c taskset -c 4-9 python3 -IB /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price.py pairs sc2-c fastapi dagster
COMMAND PEAK k2: bash /workspaces/ryo-poc-evidence/next/build/ports/wait-timing-window.sh spike-table && env TIP_PYTHON_PACK=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c-5a3556d2/crates/ryo/languages/python/benchmarks/linters/ruff ONE_PATH_IMAGES=/workspaces/idiomatic-target/ryo-spike-table/img-k2 taskset -c 4-9 python3 -IB /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price.py pairs sc2-k2 fastapi dagster

## Result

- **The acceptance decides both RESULTs, and both are FAIL.** No ruling is asked for. Each arm fails two of the four bars in 2.7, and passes the
  other two:
  - **Total instructions: PASS on both benches, both arms.** The medians are below build 139: C −0.159% fastapi and −0.254% dagster; K2 −0.171%
    and −0.357% (bar +0.200%).
  - **Gates: PASS.** All five workloads are equal for img-c and for img-k2 (`runs/sc2-{c,k2}-<w>-gate.json`: equal true, returncode 0;
    django, pandas and fastapi also archived_equal true; dagster equals the adjudicated reference).
  - **Crates (names mode): FAIL on fastapi for both arms, PASS on dagster.** On fastapi, `price-root-split.py` exits 1. For C, `core` is
    +0.2028% and `alloc` +0.6476%, both OVER (bar +0.2% on a crate of at least 1% of build 139). For K2, `core` is +0.2062% and `alloc` +0.5102%.
  - **Peak: FAIL.** For C, dagster is +1.042% (fastapi −1.898%). For K2, fastapi is +0.964% and dagster +1.226% (bar +0.500%, median of 5 paired runs).
- **Validity holds as the acceptance asserts it.** All 24 Callgrind passes ran on CPUs 4-9 in their A B B A A B places, with 24 distinct
  pids. Each tag and bench wrote its six `cg.verified` files in PLACE order (strictly rising mtimes). Every `cmd:` line names its image. Fastapi has
  no `cg.unequal-findings`, and every dagster pass's file is byte-equal to `runs/dagster-ruff-adjudicated.findings.jsonl`. All 20 peak records
  have affinity [4..9] and equal true. The three programs differ, and no counter is in either measured tree.

## Expected against actual

| # | What | Expected | Actual |
|---|---|---|---|
| H1 | U1 C against build 139, median total | fastapi −0.10 to +0.02%, dagster −0.35 to −0.20% | fastapi **−0.159%** (below the range: a larger saving than guessed); dagster **−0.254%** (in range) |
| H2 | U1 crates (names) | PASS | **FAIL on fastapi** (`core` +0.2028%, `alloc` +0.6476%, both OVER); PASS on dagster |
| H3 | U1 peak | within ±0.3% | **missed**: fastapi −1.898%, dagster +1.042% |
| H4 | K2 against build 139 | as H1, ±0.01% | fastapi −0.171% (0.012 points under C); dagster **−0.357%** (0.103 points under C): a larger saving than guessed |
| H5 | K2 against C (entry medians, same CPU set) | dagster about −0.01%, fastapi about 0 | dagster **−0.1035%** (−165,617,719 Ir); fastapi −0.0551% (−11,177,132 Ir). Both are about 10 times the guess |
| H6 | K2 peak | as H3 | **missed**: fastapi +0.964%, dagster +1.226% |

Reading the misses (inference, not measured):
- **H5.** The guess priced only the copied cells. The measured MALLOC difference (below) shows K2 also removes three allocations per keyed read,
  which the guess left out.
- **H3 and H6.** The peak bar sits inside the spread of one binary. Build 139's own five peak runs span 2.69% and 2.95% on fastapi and 1.02% and
  1.05% on dagster. Its median moves −0.340% (fastapi) and −0.212% (dagster) between the two PEAK runs of the same `vec`. Fastapi cannot hold a 0.5% bar.
- **Dagster's peak is different.** 4 of C's 5 dagster runs, and all 5 of K2's, are above the highest of build 139's paired runs. A real rise of
  about 12 MiB (about 1%) is likely in both arms; its cause was not looked for.

## Where the instructions went

SPLIT (names mode, map frozen as CRATE_MAP above). The CRATE lines over the 1% floor, and the TOTAL, follow (`price-line/sc2-{c,k2}/<bench>/CRATE-SPLIT-<bench>.md`; the full
output is in `$T/split-<tag>-<bench>.log`):

| tag, bench | executor group (`ryo_*` and their libraries) | C and runtime | `std` (total only) | `core` | `alloc` | `hashbrown` | TOTAL | exit |
|---|---|---|---|---|---|---|---|---|
| sc2-c fastapi | −0.0732% | −0.4183% | −1.0611% | **+0.2028% OVER** | **+0.6476% OVER** | −0.0621% | −0.1590% | 1 |
| sc2-c dagster | −0.2456% | −1.3392% | +0.4373% | +0.0422% | −0.2926% | −0.0526% | −0.2543% | 0 |
| sc2-k2 fastapi | −0.1315% | −0.5308% | −0.6089% | **+0.2062% OVER** | **+0.5102% OVER** | −0.0438% | −0.1709% | 1 |
| sc2-k2 dagster | −0.2536% | −1.4647% | −0.2921% | +0.0520% | −0.4788% | −0.0516% | −0.2536% | 0 |

Names mode groups every function by the first segment of its name. Generic `core` and `alloc` code instantiated for the executor's types
(iterator adaptors, `Vec` growth) therefore counts under `core` and `alloc`, not under the executor group. On fastapi, C moves the routed paths behind
cursors and `TableWrite` (`gather`, `append`, `extend` over `map`). That plausibly shifts instructions from the executor group and `std` into `core` and `alloc`
while the total falls. This is inference: no function-level diff was made. In build 139's own pairs, `core` and `alloc` agree between the two tags' base arms to
0.0005% and 0.012%. So the OVERs are not noise in the base: the entry arms' `core` and `alloc` rose.

MALLOC (G3, `price-malloc-calls.py`, informational, medians of three passes):

| tag, bench | b139 calls | spike calls | delta |
|---|---|---|---|
| sc2-c fastapi | 20,766,721 | 20,971,206 | +0.9847% (OVER its +0.5% bar) |
| sc2-c dagster | 72,326,753 | 72,911,462 | +0.8084% (OVER) |
| sc2-k2 fastapi | 20,767,293 | 20,920,341 | +0.7370% (OVER) |
| sc2-k2 dagster | 72,326,664 | 72,552,504 | +0.3122% |

K2 against C: −50,865 calls on fastapi and −358,958 on dagster. C made three allocations per keyed read: `column_into`'s `with_capacity`, the
caller's `Vec` and the `collect` into `Vec<u64>`. spike-c.md:38 counted 17,380 and 119,471 such reads; three times that is 52,140 and 358,413. K2's
pooled list removes almost all of them. C's own MALLOC rise against build 139 (about +0.8 to +1.0%) is not from this read. Its cause was not looked for.

K2 against C, instructions (entry medians, both on CPUs 4-9): fastapi −11,177,132 Ir (−0.0551%), dagster −165,617,719 Ir (−0.1035%).

Build 139 against itself (the base arm of the two tags, the same `vec`): fastapi −0.0431% and dagster −0.0005% between medians, inside
nc117ab's 0.076% spread.

Timed SPLIT: dagster names-mode SPLIT took 4.0 s wall for each tag (fastapi 3.8 s). The acceptance's four SPLITs therefore take about 16 s.

Stale images (round 2 note 8, checked by hand): img-c/revision was written at 03:19:05 and sc2-c's first `cg.verified` at 03:23:00. img-k2/revision
was written at 03:21:03 and sc2-k2's first `cg.verified` at 03:25:48. Each image is older than its tag's first pass.

## What was not exercised

- **Variant C's 17 NOT TESTED places** (spike-c.md, `native_get` .. `distinct_interp`): unchanged in RV and K2.
- **The other kernels' probe-key lists**, swept and named in commit K2's message:
  - band.rs:153-160 and :169-175: an `FxHashSet` of evaluated keys collected into a `Vec<u64>`, sorted in the first;
  - select_kernel.rs:808-819: the pooled `b.keys`, filled from `get`, sorted and deduplicated;
  - tree_class.rs:58-72: `frontier`, `inner` and `has_label`.

  Each is a list of cells that a kernel builds, owns and passes to `Exec::probe`. None is a stored column, so `TablePort::keys` does not serve
  them, and K2 leaves them as build 139 has them. The other three `probe` callers pass on a `keys` they were given: antijoin_kernel.rs:94
  (`keyed_left`), select_kernel.rs:649 and union_kernel.rs:117.
- **knock's right-key hash set** (antijoin_kernel.rs:185 at C, :181 at K2): unchanged.
- **`Exec::probe` and its 7 callees** keep `keys: &[u64]` (mechanisms.md M7). The lent `&[CellWord]` reaches them through `words_of`.
- **The key pool under nesting.** `KEY_POOL` is a stack, so a keyed antijoin nested inside `probe` takes another spare. Whether any request
  nests one was not measured, because there is no counter build (PM decision 3).
- **The TypeScript, Rust and Tastemaker images**: not built (scope, "What does not apply").

## Findings for the sheets

| Sheet | Finding |
|---|---|
| table (api.txt) | `TableRead::column_into` is gone from the trait and both impls, and the executor compiles without it (`column_into` lines: 4 to 0). A new line is needed for the listing: `TablePort::keys(&mut self, &Table, ColumnNumber) -> Self::Keys<'_>`, with `type Keys<'s>: Deref<Target = [CellWord]>`: the store's sorted, deduplicated key list, lent and handed back on drop. api.txt:144 and mechanisms.md M6 (line 40) still describe the keyed read as cursor plus `distinct`; they need PM decision 1's form (`TablePort::keys`). |
| table (api.txt) | `CellWord` needs `#[repr(transparent)]` for as long as any `&[u64]` consumer takes the store's keys without a copy (`words_of`, one `unsafe`; `unsafe {` count 2 to 3). Once operators types `Exec::probe` as `&[CellWord]`, both the view and the attribute's reason go away. |
| store | The key pool is a thread-local stack of spare `Vec<CellWord>`, re-entrant. A spare over 1 << 16 capacity is dropped, as with the dedup scratch, and handing a spare back uses `try_with`, so a drop during thread teardown cannot panic. It removes three allocations per keyed read (−358,958 malloc calls on dagster against C) and cuts −0.10% of dagster instructions against C. |
| operators | The keyed antijoin holds no list of cells. Its keyed read is two lines: `store.keys(..)`, then `ex.probe(.., words_of(&keys))`. PM decision 1 ("operators never own a Vec of cells") also reaches band.rs, select_kernel.rs and tree_class.rs (above), which still build and own probe-key lists. `keys` serves only a stored column, so those lists need their own store call, or a ruling. |
| gate (gate-nocopy.md, PM decision 2) | A +0.5% peak bar on 5 paired runs cannot hold on fastapi: one binary's runs span 2.7 to 3.0%, and its median moved 0.34% between two runs of the same `vec`. A peak bar needs more repeats or a noise-derived bound. On dagster the spread is about 1%, and both arms sit about +1% above build 139, which looks real. Neither crates verdict in names mode separates generic `core`/`alloc` code from the executor's own (the fastapi OVERs). |

## Forced changes

None. Commit K2 is 2.3 as pinned:
- table_port.rs: the trait's `Keys<'s>` and `keys`;
- table_store.rs: `LentKeys`, `KEY_POOL`, `keys` with the pinned body, and `words_of`;
- antijoin_kernel.rs: the two kernel body lines and the import;
- language types.rs: `#[repr(transparent)]`.

The compiler asked for nothing more. `cargo check --offline -p idiomatic-sh-ryo-executor` passes. LentKeys draws one new warning, the
`missing_debug_implementations` class that every struct in C's table_store.rs already has.

Two applications of builder notes stay inside 2.3's shape:
- `LentKeys::drop` uses `KEY_POOL.try_with` (round 2 note 9).
- A spare over 1 << 16 capacity is dropped before `clear`, not after. The rule is the same.

Two sightings, not changes:
- img-c's `vec` sha256 is now `910ce71b..`. spike-c.md recorded `9af8b5fe..` for the same revision and OUTDIR path. The difference was not
  investigated. The acceptance proves img-c is its revision, and its gates are equal.
- The first GATE c launch never ran. zsh did not word-split the recorded command, so price.py was not started and nothing was written. GATE c
  was then run from the recorded command file through `bash -c`. GATE k2 and both PEAKs were run the same way.

## Not checked

- ONE_PATH_IMAGES of a GATE or PEAK record is not provable from the record. The `sc2-*-gate.json` and `sc2-*-<bench>-<n>.json` files do not
  name the image they ran. It rests on the COMMAND lines above, which are the lines run: each was written to
  `$T/command-{gate,peak}-<arm>.txt` and executed from that file.
- The cause of the fastapi `core`/`alloc` OVERs, and of C's +0.8 to +1.0% malloc rise: no function-level diff was made.
- The cause of the dagster peak rise of about 1% in both arms.
- Whether any request nests a keyed antijoin inside `probe`, which would put two spares on the pool's stack.
- Round 2 note 8 (stale images) was checked by hand, not by the acceptance (see "Where the instructions went").
