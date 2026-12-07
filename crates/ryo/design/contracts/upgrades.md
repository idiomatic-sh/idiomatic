# Speed upgrades in this build

BEAD: ryo-fmx3.1.13.23.4.176

The build moves Ryo's code into the agreed tree, and each crate is built once, with the fastest measured way in from the
start. This page holds the seven speed upgrades the measurements name, in the crates that carry them. A builder reads
the sections its brief names before its first step; they are part of the crate's work order, not later perf work.

Owner: "take all the gains that we have across all the different branches and forks and bring them all together so we
have a single approach that is the best of everything combined"; "because we had many forks of perf gians we want the
best of all"; "i thought we were aligning on moving the speed upgrades in right off the bat".

## 0. Read first

### 0.1 Sources

<table>
<tr><th>Key</th><th>Path (under <code>$E = /workspaces/ryo-poc-evidence/next</code>)</th><th>What it is</th></tr>
<tr>
<td>REPORT</td>
<td><code>build/join-split/REPORT.md</code></td>
<td>the measured split of the join loss: Callgrind instructions (Ir), fastapi, one worker, build 139 against the
pre-join control <code>5e10c3cbd</code>, both on build 139's rule pack, findings byte-identical</td>
</tr>
<tr>
<td>BYFILE</td>
<td><code>build/join-split/out/fastapi-1cpu-driver-by-file.md</code></td>
<td>the same split by engine function</td>
</tr>
<tr>
<td>SCOPE</td>
<td><code>build/join-split/GAINS-SCOPE.md</code></td>
<td>where each upgrade's code is, what it was measured on, what cannot be moved</td>
</tr>
<tr>
<td>T1</td>
<td><code>build/ports/stage2/trial-1/summary.txt</code></td>
<td>landing-138/trunk trial and partition fix ceb2047110</td>
</tr>
<tr><td>WP</td><td><code>build/one-engine/WORKERS-PRICE.md</code></td><td>the frozen prepared set's port notes</td></tr>
<tr>
<td>PREP</td>
<td><code>build/redo-fills/runs/p7/p8run-fastapi-10.err:16</code>, <code>p8run-fastapi-1.err:15</code></td>
<td>the tip's <code>prep=</code> counter at ten workers and at one</td>
</tr>
<tr>
<td>R</td>
<td><code>/workspaces/idiomatic-public-benchmark</code> (read only)</td>
<td>the code: build 139 <code>2a207464c</code>, the control <code>5e10c3cbd</code>, the frozen set
<code>89d13a19ee</code></td>
</tr>
</table>

### 0.2 What this page settles, and what it overrides

Build each upgrade at first implementation. Section 4 supersedes D1 for the shared records it names.
Use the owning moves.tsv rows below. On a discrepancy stop that item and follow BUILD.md §6.
Before B2 verify one active declaration per qualified name for execute's ScanUseCaseImpl::Shared and FrozenScan,
programs' BoundPrograms and operators' PreparedProgram. Exclude removed listing entries.

### 0.3 What no upgrade may lose

| Hold | Figure | Checked by |
|---|---|---|
| Live Root check | 38,181,567,215 to 35,393,101,848 Ir (7.3%, REPORT:136) | Paired product check, gate-outcome §8.3 |
| Findings and parity | Identical on all workloads | Benchmark identity and parity below |
| Every cell | no bar cell worse than build 139 beyond its noise floor | `gate-compare.py` (gate-outcome.md section 6) |

Replay compares the two SDKs on identical manifests, CPU masks and receipts. Both the absolute ceiling and matched 139
Ir hold remain pending until
the comparable product check runs against the candidate SDK. Keep all five D4 reuses.
In Bash with REV and IMAGES set to the candidate revision and absolute image directory after the three parity runs:

```bash
set -eu -o pipefail
E=/workspaces/ryo-poc-evidence/next
P="$E/build/ports"
S="$E/build/one-engine/scripts"
bash "$P/short-check.sh" "$REV" --images "$IMAGES"
export ONE_PATH_IMAGES="$IMAGES" TIP_TREE="$PWD"
export TIP_PYTHON_PACK="$TIP_TREE/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff"
python3 "$S/three-scores.py" "gate$REV" |
  grep -Fx 'SCORES ruff 12770 of 13167 | oxlint 2644 of 2687 | clippy 1015 of 1015'
```

Expect identity PASS and parity 12770/13167, 2644/2687 and 1015/1015.

### 0.4 The upgrades and their crates

<table>
<tr><th>#</th><th>Upgrade</th><th>Crates</th><th>Listing lines</th></tr>
<tr><td>1</td><td>The per-file screen filter</td><td>application/screen</td><td>none</td></tr>
<tr>
<td>2</td>
<td>One plan per load, one lowering</td>
<td>domain/plan, domain/programs, domain/operators, application/execute</td>
<td>comment lines only (section 2.3)</td>
</tr>
<tr>
<td>3</td>
<td>One admission, and the start-up work before the first file</td>
<td>inbound/lint, domain/programs, domain/plan</td>
<td>none</td>
</tr>
<tr>
<td>4</td>
<td>Shared preparation</td>
<td>execute, programs, operators, screen</td>
<td>Active declarations in §0.2</td>
</tr>
<tr>
<td>5</td>
<td>The file-existence lookups once per run</td>
<td>languages (python), outbound/corpus, inbound/lint</td>
<td>none</td>
</tr>
<tr><td>6</td><td>The index builds</td><td>domain/table, domain/operators</td><td>none</td></tr>
<tr><td>7</td><td>The I001 rule</td><td>benchmarks (the Ruff pack)</td><td>none</td></tr>
</table>

## 1. The per-file screen filter

### 1.1 Measured cause

- The pair screen costs +1.00 billion Ir on fastapi at one worker, 16.4% of the driver's gap (REPORT.md:79).
  `File::pass` runs 2,788,229 times against the control's 350,349; `pass_miss` adds 2,477,722 calls; `nodes_miss` runs
  1,337,889 times against 922,302. The row "The pair screen" is 1,455,145,815 Ir in the control and 2,222,024,569 in
  build 139 (REPORT.md:61).
- Build 139 marks each live binding's roots per file in `Checks::exclude` (`2a207464c:crates/ryo/crates/executor/src/
  check_session/pairs.rs:168`). Of 517,902 rule-files, 24,230 survive after pair checks mutate the control bitmap
  (bench.rs:1818–1832). The pre-check count is unmeasured.

### 1.2 The faster code

`5e10c3cbd:crates/ryo/crates/engine/benches/vec/file_skip.rs:1-154` (`Skip`), called from
`5e10c3cbd:crates/ryo/languages/python/benchmarks/vec/bench.rs:1627` (built once per run) and `:1798-1827` (per file).

- `Skip::new` (:29-91) stores every rule's kinds-and-fields clauses and word clauses once, flat, with a clause shared
  by many rules stored once.
- `Skip::file` (:96-103) tests each distinct kinds-and-fields clause once per file against the file's kinds and fields
  bitmaps.
- `Skip::alive` (:107-114) keeps a rule only when every one of its clauses holds.
- `Skip::words_alive` (:117-153) tests a rule's word clauses only for a rule the kinds keep, each distinct word clause
  once per file (a memo stamped by the file).
- Only alive rules reach the pair checks (`program.file(.., &mut alive, ..)`, bench.rs:1818–1827).

### 1.3 What the builder of application/screen does

- `Screens` (made by `prepare_screens`, application/screen/api.txt:35) holds the flat clause tables of `Skip::new`,
  built from the
  clauses build 139's `Clauses` computes (`pair_skip.rs`, screen moves.tsv:71-74). `ScreenScratch` holds the per-file
  answers (`held`, the word memo).
- Use ScreenFile::tree for kinds, ScreenFile::field_words and TreeRead::ids_of_field for current-file field codes,
  and ScreenFile::words for words. ScreenFile::complete governs separate kinds/fields/words coverage. Keep bindings
  with an incompletely projected alternative that could still match. Only proven failures skip Checks::exclude.
  Require application/screen/tests.tsv:12 and :16. Move application/screen/moves.tsv:127–128, following bench.rs:1827.

### 1.4 Target

<table>
<tr><th>Line</th><th>Build 139</th><th>Target</th><th>Source</th></tr>
<tr>
<td>fastapi one worker, row &quot;The pair screen&quot; (<code>price-root-split.py</code>)</td>
<td>2,222,024,569 Ir</td>
<td>the control's 1,455,145,815 Ir</td>
<td>REPORT.md:61</td>
</tr>
<tr>
<td><code>File::pass</code> calls, fastapi</td>
<td>2,788,229</td>
<td>the control's 350,349</td>
<td>REPORT.md:79</td>
</tr>
<tr>
<td>Gate cells</td>
<td>Python CPU at one worker, ten-worker wall (gate-outcome.md section 8.4)</td>
<td>better than build 139 beyond NF</td>
<td>gate-outcome.md section 8.4</td>
</tr>
</table>

### 1.5 Must not lose

Section 0.3. A rule the filter rejects must be one build 139's checks also reject: findings identical, and the
Tastemaker replay receipts byte-equal.

### 1.6 Not settled

The filter was measured on Python only (the control is the Python bench driver). Its effect on TypeScript and Rust is
not measured; those cells are held to build 139.

## 2. One plan per load, one lowering

### 2.1 Measured cause

- The plan lowered together, cut per program, merged back and bound costs +1.03 billion Ir at one worker, 16.9% of the
  driver's gap (REPORT.md:80): `SharedSteps::append` 282,041 calls against 0 in the control, `plan_load::from_typed`
  43,031 calls. The row "Lowering and plan admission" is 544,088,380 Ir in the control and 1,470,823,231 in build 139
  (REPORT.md:60).
- At zero files, lowering and admission add +577.6 M Ir (REPORT.md:111); expansion runs about twice
  (`expansion::lets` 594,731 calls against 272,001; REPORT.md:117). Preparing and evaluating the per-program plans
  before the first file adds +927.8 M Ir, dropping them +333.2 M (REPORT.md:110, :112, :124).
- RUF100 is lowered alone with its 410 producers: 64 ms in the pre-fix trial (T1:3-4).

### 2.2 The faster code

- `5e10c3cbd:crates/ryo/crates/engine/benches/vec/lower.rs:193-210` (`read_pack`, `second_half_plan`), called once per
  run at `reader_run.rs:156-160`: the pack is lowered once into one plan with every emit, with no per-rule renumbered
  copy and no merge.
- `5e10c3cbd:crates/ryo/crates/engine/benches/vec/finisher.rs:50-62` (one evaluator, `Exec::new(plan)`, for the run) and
  `:150-179` (per file one `File` sized to the plan; every wanted emit evaluated against it, so a step shared by rules
  is made once per file).
- On the session driver build 139 descends from, no commit holds one plan (SCOPE gain 3a). Build 139 lowers per module
  catalog, splits each query out with its reachable steps renumbered (`2a207464c:crates/ryo/crates/executor/src/
  lower.rs:172-203`), and merges the copies back per worker per visit (`check_session/shared.rs:17-84`, called at
  `check_session.rs:981`, `:989-990`).

### 2.3 What the builders do

- **domain/plan.** A load's rules are lowered once. A rule with observations (RUF100) is lowered with its batch, and
  its producers are read from that lowering by ordinal (`ObservationProducer { rule, output }`, domain/plan/api.txt:45),
  not
  pushed as text and lowered again (`query_parts`, lower.rs:90-115). This is lever L3 and M11's draft form ("named by
  rule id without text, each parsed once").
- Lint resolves producer references. Programs receives rule text and calls its injected ryoql parser once per source
  inside measured load. Plan lowers each compatible load once. Programs makes each rule's logical and
  prepared plan at load for Programs::plan. Partition each target's qualified places by load, including unclaimed.
  Bind and prepare the group's merged plan before spread. Ordinals are local to their load. Each worker reuses
  separate evaluator buffers per active plan across files. Rules share node results within that file and plan.
- Move domain/plan/moves.tsv:151, domain/programs/moves.tsv:40 and application/execute/moves.tsv:127–128.

### 2.4 Target

<table>
<tr><th>Line</th><th>Build 139</th><th>Target</th><th>Source</th></tr>
<tr>
<td>fastapi one worker, row &quot;Lowering and plan admission&quot;</td>
<td>1,470,823,231 Ir</td>
<td>the control's 544,088,380 Ir</td>
<td>REPORT.md:60</td>
</tr>
<tr>
<td><code>SharedSteps::append</code> calls, fastapi</td>
<td>282,041</td>
<td>the control's 0 (the part left by the split, section 2.6, is recorded)</td>
<td>REPORT.md:80</td>
</tr>
<tr>
<td><code>expansion::lets</code> calls at zero files</td>
<td>594,731</td>
<td>the control's 272,001</td>
<td>REPORT.md:117</td>
</tr>
<tr>
<td>Gate cells</td>
<td>Python start-up, Python CPU at one worker</td>
<td>better than build 139 beyond NF</td>
<td>gate-outcome.md section 8.4</td>
</tr>
</table>

### 2.5 Must not lose

REPORT:148 measures evaluation and setup separately. Cross-request plan reuse was the earlier audit's explanation.
Keep M19 in full.

### 2.6 Not settled

- The per-rule split itself. The control has none; dropping it changes plan's `PlannedRule.steps` and `Plan` (plan
  api.txt:129, :99) and every reader of a rule's own steps (screen's cut mapping through `BoundPrograms::node`, the
  cross-file run's `Programs::plan(rule)`). No session-driver code drops it and no line for it is agreed, so this build
  keeps the split as listed. The instruction remainder (`SharedSteps::append` calls) is recorded at the gate as the
  measured reason.
- One plan across module catalogs (equal steps as one node, programs decision 7): no code anywhere (SCOPE gain 3e).

## 3. One admission, and the start-up work before the first file

### 3.1 Measured cause

- Zero-file start-up on fastapi's pack: build 139 2,934,340,297 Ir against the control's 700,471,502 on the same pack,
  4.19 times (REPORT.md:100-104); recorded 74 -> 296 ms (REPORT.md:15).
- T1:3, pre-fix trunk, one worker, instrumented clocks: lowering of the 412 rules in one batch 95-98 ms; RUF100 lowered
  alone 64 ms
  (section 2); per-rule typing in `Admission::prepare`/`file_steps` 103 ms; partition 21 ms (fixed there); an empty
  epoch
  19 ms.
- Build 139 admits twice: the SDK's `admit` re-shapes each request per round and `epoch` counts an observation epoch
  every round, even an empty one (`2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:374-394`,
  `:477-725`); the executor admits again per program and host schema, building a throwaway evaluator per rule to type
  its file steps (`executor/src/check_session/replay/batch.rs:149-213`, `:195-204`) (SCOPE gain 2a).

### 3.2 The faster code

No commit holds one admission on the session driver (SCOPE gain 2a). The old Python driver admits once
(`5e10c3cbd:crates/ryo/crates/engine/benches/vec/reader_run.rs:144-200`): it reads the request, lowers the pack once and
declares the bases on one run. It served one request and no host tables, so it is the model, not a source. T1:4
identifies lowering, typing and partition. Section 3.3 defines the admission unit.

### 3.3 What the builders do

- **inbound/lint.** After replay and live reuse submit one LoadGroups envelope in first-occurrence order with one
  LoadRequest per missing compatible rule/schema group. Skip load on an empty envelope and scan on full replay.
  Count only nonempty observation epochs.
- **domain/programs** (lever L2). `Load::load` (domain/programs/api.txt:30) computes each rule's admission flags
  (`Programs::admission`, :79) from plan's cut and slice, with the file steps typed from the shapes plan's lowering
  carries (plan moves.tsv:98, :110). It builds no throwaway evaluator per rule.
- **domain/plan.** The partition (`batch.rs:149-204`, plan moves.tsv:110) reads shapes from `OperatorCatalog::shape`, as
  its row says; no `exec.schema` call.
- Move inbound/lint/moves.tsv:10–12 and domain/programs/moves.tsv:43.

### 3.4 Target

<table>
<tr><th>Line</th><th>Build 139</th><th>Target</th><th>Source</th></tr>
<tr>
<td>Zero-file start-up, fastapi's pack</td>
<td>2,934,340,297 Ir</td>
<td>the control's 700,471,502 Ir (sections 2 and 3 together)</td>
<td>REPORT.md:100-102</td>
</tr>
<tr><td>The empty epoch</td><td>19 ms</td><td>0</td><td>T1:3</td></tr>
<tr>
<td>Per-rule typing at load</td>
<td>103 ms</td>
<td>the part left in the new tree, recorded (section 3.6)</td>
<td>T1:3</td>
</tr>
<tr>
<td>Gate cells</td>
<td>Python start-up on the four Python benches; the TypeScript and Rust start-up cells held</td>
<td>Python start-up better than build 139 beyond NF</td>
<td>gate-outcome.md section 8.4</td>
</tr>
</table>

Measure a fresh metered 139 phase baseline. T1 compared landing-138 and trunk with ceb2047110 (partition 21.1 to
0.6 ms). Its pre-fix phase clocks are separate from the measured zero-file 139 Ir above.

### 3.5 Must not lose

Section 0.3. Lint's reuse of admissions per program and host schema between calls (owner D4 part 2, mechanisms.md
M19) stays: one admission per call never means admitting again on the next call.

### 3.6 Not settled

- How much of the 103 ms of typing is left once plan's lowering carries shapes (plan moves.tsv:98, :110): not checked
  (SCOPE gain 2c).
- TypeScript and Rust start-up (21.7 to 27.4 ms at nf139) are not split by cause (SCOPE gain 2b).

## 4. The prepared set shared by every worker

### 4.1 Measured cause

- The tip's `prep=` counter on fastapi: 1.637 CPU-s at ten workers against 0.351 at one (PREP). The re-binding excess is
  about 1.29 CPU-s of fastapi's ten-worker CPU (SCOPE gain 1b). The headline 3.619 -> 1.380 CPU-s mixes this with
  sections 1 to 3 and the pack (SCOPE gain 1b), so it is not this section's own figure.
- Build 139 binds every program per shard: at six shards fastapi makes `requirement_bindings=2472` against 412 and
  `SharedSteps::append` 1.04 M calls against 0.28 M, +3.98 billion Ir (+24.4%) over one shard (REPORT.md:92).

### 4.2 The faster code

Only in the old vec driver, `89d13a19ee:crates/ryo/crates/engine/benches/vec/` (SCOPE gain 1a):

- `finisher/worker.rs:34-92` (`Finisher::worker_settings`) builds the frozen set once on the owner: the nodes reachable
  from the selected emits (:49-56), static file tests, shapes, matcher-free select records and their kernel recipes,
  project tables, constant tables and compiled patterns. `Settings::open` (:96-158) opens each worker from it.
- `finish/worker_schemas.rs:97-163` (`Exec::freeze_shapes`) forces every selected emit's schema, dedups the column
  shapes, and binds each matcher-free select and its kernel recipe on the owner. A select with a regex is left to each
  worker "to keep its search cache private" (:136-150). A failing schema or kernel is dropped so the visit keeps its
  error (:100-102, :155).
- `finish/worker_patterns.rs:16-45` (`Patterns::for_workers`) compiles each literal regex and glob of the selected
  nodes once; a worker clones the compiled pattern at its first use.
- `finish/constants.rs:96-155` shares constant tables, and `workers.rs:6-116` runs the shards. Call site:
  `reader_run.rs:333-338`.
- What each worker still copies: the word dictionary (`Settings::open`, worker.rs:102-103). Literal ids in the shared
  records are interned by the owner, so they hold in every copy.

### 4.3 What the builders do

- Execute prepares each (target, compatible load) group, including unclaimed. Seed from that load's Programs::symbols,
  bind, prepare screens with the same mutable interner, then freeze. Spread homogeneous jobs. Open with Shared,
  WorkerShare and JobRules. Use Dictionary::seeded and reuse separate FileBuffers per active plan across files.
- **domain/operators.** `Prepare::prepare` (operators api.txt:34), run once per target and compatible load, also makes
  the
  records the prototype shares: the shapes of every node, each matcher-free select record and its kernel recipe (build
  139's `ksel_prep`), static file tests and compiled literal patterns. They are held in `PreparedProgram` (already
  `Send + Sync`, api.txt:113–116) and read by every worker's `FileBuffers`. A select with a regex binds at its first ask
  in
  each worker. Other records covered by operators decision 12 stay first-ask per worker. A malformed pattern
  required for admission refuses that rule with its step and sources, even when no files reach it. Discard a failed
  speculative recipe and surface its fault only if a file visits that node (domain/operators/spec.md §8).
- Screen prepares admitted roots once per group between bind and freeze (application/screen/api.txt:35).
- **What is not moved, and why.** Shared constant tables: the prototype copies every column into each worker
  (`Stored::local`, constants.rs:74-93), which PATTERN.md 6.8 and gate-nocopy.md forbid outside table and store, and
  store's `Table` is not `Send`. Constant tables stay first-ask per worker (D1). The word dictionary as a layer, not a
  copy (lever L8): not part of what was measured.
- Move application/execute/moves.tsv:127–128, domain/programs/moves.tsv:69 and domain/operators/moves.tsv:880–881.
  Use the active Shared alias to FrozenScan, shared BoundPrograms and PreparedProgram.

### 4.4 Target

<table>
<tr><th>Line</th><th>Build 139</th><th>Target</th><th>Source</th></tr>
<tr>
<td><code>requirement_bindings</code> on fastapi at six shards</td>
<td>2,472</td>
<td>412, as at one shard</td>
<td>REPORT.md:92</td>
</tr>
<tr>
<td>Fastapi six shards against one</td>
<td>+3.98 billion Ir (+24.4%)</td>
<td>Paired shard experiment below</td>
<td>REPORT:92</td>
</tr>
<tr>
<td>fastapi <code>prep=</code> at ten workers</td>
<td>1.637 CPU-s</td>
<td>the one-worker 0.351 CPU-s</td>
<td>PREP; SCOPE gain 1b</td>
</tr>
<tr>
<td>requirement_programs</td>
<td>Sum over opens per call</td>
<td>Invariant at one and ten workers on all eight corpora</td>
<td>execute spec</td>
</tr>
<tr>
<td>Python wall10, cpu10, heap10</td>
<td>Same-window 139</td>
<td>Beat NF on fastapi, Django, pandas and dagster</td>
<td>gate-outcome §8.4</td>
</tr>
</table>

Hold TypeScript and Rust cells at their individual floors. Charge each owner insertion once across shards on a miss.
Collect phase and open totals via injected instruments (application/execute/brief.md §5). Time with InstrumentsOff.
At fixed affinity and input establish a shard-specific NF from repeated matched one-shard self pairs using
gate-outcome §6. Require absolute six-versus-one median Ir difference divided by one-shard median within that NF.
Run ordinary G1 independently.

### 4.5 Must not lose

Section 0.3. Share each compatible load/target's prepared subset for the call. Retain the session's D4 reuse
between successive Tastemaker calls.

### 4.6 Not settled

- TypeScript and Rust were never measured with the frozen set (SCOPE gain 1b); their ten-worker cells are held to build
  139.
- Cross-file rules under the frozen set: the prototype shared project tables through the vec driver only, not checked
  beyond that (SCOPE gain 1b).
- The word dictionary as a layer (lever L8) and shared constant tables: not in this build (section 4.3).

## 5. The file-existence lookups once per run

### 5.1 Measured cause

- `Environment::physical` costs 693.3 M Ir in 1,586,312 calls on fastapi's 1,239 files, and python's
  `project_namespace` service +154.0 M; 0 Ir in the control. Together +0.90 billion, 14.7% of the driver's gap
  (REPORT.md:81; BYFILE:23, :89).
- Python's project contract asks `entry_state` for five probes per dotted prefix per search root per file
  (`2a207464c:crates/ryo/languages/python/src/domain/project_namespace/service.rs:63-82`, `:121-169`; called from
  `inbound/contracts/project/contract.rs:249-250`, `:378-381`). Each probe goes through `FileProject::entry` to
  `Environment::physical` (`2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:615-646`), which locks a
  mutex and looks the path up in a `BTreeMap<PathBuf, ..>` memo (REPORT.md:123).

### 5.2 The faster code

`5e10c3cbd:crates/ryo/languages/python/benchmarks/vec/provider_packaging.rs:186-232`: the provider classifies each
dotted path once per run and keeps the answer in a hash map keyed by the dotted text (`classified`, :196-232). A dotted
path whose parent was observed with no directory is answered absent with no lookup (:202-205), and a search root where
the parent is not a directory is not probed (:210).

### 5.3 What the builders do

- **languages (python).** `project_namespace::service::classify` skips the five probes of a dotted path under a search
  root where its parent's directory probe answered `Absent` (the control's :202-205 and :210); a parent answered
  `Unknown` is probed as build 139 probes it, so no answer changes.
- **outbound/corpus.** Cache physical observations by native path in a hash map from the first build.
  CorpusPort::observe_entry reads the physical entry. CorpusPort::observed sorts borrowed paths for receipts.
- **inbound/lint.** The walk bridge checks the given overlay first, then asks the physical corpus on a miss.
  The collection bridge reads the physical corpus directly (inbound/lint/spec.md:290–293).
- Move languages/moves.tsv:1346 and outbound/corpus/moves.tsv:62.
- Listing lines: corpus `observe_entry` takes a native path; `observed` lends sorted keys and states to its visitor.

### 5.4 Target

<table>
<tr><th>Line</th><th>Build 139</th><th>Target</th><th>Source</th></tr>
<tr>
<td><code>observe_entry</code> (build 139's <code>Environment::physical</code>), fastapi one worker</td>
<td>693.3 M Ir, 1,586,312 calls</td>
<td>the control's 0 Ir for the environment; the part left is recorded (section 5.6)</td>
<td>REPORT.md:81</td>
</tr>
<tr>
<td>python <code>project_namespace</code>, fastapi one worker</td>
<td>+154.0 M Ir over the control</td>
<td>the control's</td>
<td>REPORT.md:81</td>
</tr>
<tr>
<td>Gate cells</td>
<td>Python CPU at one worker</td>
<td>better than build 139 beyond NF</td>
<td>gate-outcome.md section 8.4</td>
</tr>
</table>

### 5.5 Must not lose

Section 0.3. The project-namespace-membership rows are identical: the skip applies only where the parent's directory
answered `Absent`.

### 5.6 Not settled

The control's memo is per run and keyed by the dotted path, held by the provider. In the new tree a language reads the
project only through `FileProject::entry` (outbound/language/api.txt:256), handed per visit; no listed line gives a
language run-lived state. A memo by dotted path across files needs such a line, and none is agreed. This build takes
the parts above; the instruction remainder of section 5.4 is recorded at the gate as the measured reason.

## 6. The index builds

### 6.1 Measured cause

Evaluation machinery costs +0.62 billion Ir, 10.3% of the driver's gap (REPORT.md:83). The largest part is
`Index::from_keys`: 549.0 M Ir in 109,162 calls (BYFILE:91), against about 391 M for the control's `Index::build`. It
is the same code, split out, run more often (REPORT.md:125). Build 139 reports `distinct_pairs=24,269`,
`evaluated=23,882`; the control 24,332 emits asked, 9,513 decided empty before running and 14,819 run. The counters are
not defined alike, so the difference is not a measured count; it is consistent with build 139 evaluating pairs the
control decides empty first (REPORT.md:125).

### 6.2 The faster code

None of its own: `Index::build` (`5e10c3cbd:crates/ryo/crates/engine/benches/vec/finish.rs:3871`) and build 139's
`Index::from_keys` (`2a207464c:crates/ryo/crates/executor/src/finish.rs:3854`) are one body. The control's fewer calls
come with its fewer evaluated pairs: the per-file filter (section 1) and one set of step buffers per file over one plan
(section 2).

### 6.3 What the builders do

- **domain/table.** `ryo_table::row_lookup::service::IndexBuilder::build` takes the caller’s ordered key iterator and preserves the dense/sparse postings algorithm and reuse caps (domain/table/api.txt; domain/table/moves.tsv).
- **domain/operators.** The keyed kernels use a builder created with the worker’s measuring kit. Nothing new is built for this section.
- Capture paired fastapi traces by gate-nocopy §8.1 with GATE_CONFIG the absolute join-split/gate-paths-1cpu.conf.
  Require equal findings. From the evidence build directory with TAG the fresh trace tag:

```bash
set -eu -o pipefail
J=$PWD/join-split/scripts
A=$PWD/one-engine/runs/price-line/$TAG/fastapi
python3 -I - "$J/js-engine-split.py" "$A/old" "$A/entry" "$A/index-by-file.md" <<'PY'
import runpy, sys
sys.argv = sys.argv[1:]
arms = runpy.run_path(sys.argv[0])
for rows, name in [(arms['B'][1], '<executor::finish::Index>::from_keys'),
                   (arms['N'][1], 'ryo_table::row_lookup::service::IndexBuilder::build')]:
    hits = [(key, ir) for key, ir in rows.items() if key[1].replace('::::', '::').removesuffix('::') == name]
    assert hits and all('::' in key[1] for key, ir in hits), (name, hits)
    print(name, hits, sum(ir for key, ir in hits))
PY
for arm in old entry; do
  pat='^<ryo_executor::finish::Index>::from_keys$'
  if [[ $arm == entry ]]; then pat="^ryo_table::row_lookup::service::IndexBuilder(?:(?:::)?<.*>)?::build(?:(?:::)?<.*>)?('[0-9]+)?$"; fi
  python3 -I "$J/js-callers.py" "$A/$arm/trace.cg" "$pat" "$(wc -l < "$A/$arm/trace.cg")" |
    awk '/callees matched 0;/ {exit 1} $3=="calls" {gsub(/,/,"",$2); n+=$2} END {print n; if (!n) exit 1}'
done
```

Expect positive external call totals. Use the splitter's per-function measure(folder) attribution including library
caller shares even for functions outside the printed top rows.

### 6.4 Target

<table>
<tr><th>Line</th><th>Build 139</th><th>Target</th><th>Source</th></tr>
<tr>
<td><code>ryo_table::row_lookup::service::IndexBuilder::build</code>, fastapi one worker</td>
<td>548,984,111 Ir, 109,162 calls</td>
<td>the control's <code>Index::build</code>, about 391 M Ir</td>
<td>BYFILE:91; REPORT.md:83</td>
</tr>
<tr>
<td>Gate cells</td>
<td>Python CPU at one worker</td>
<td>better than build 139 beyond NF</td>
<td>gate-outcome.md section 8.4</td>
</tr>
</table>

### 6.5 Must not lose

Section 0.3.

### 6.6 Not settled

The cause of the extra calls is not split further than section 6.1 states. If the calls stay above the control's once
sections 1 and 2 are in, the gate records the measured remainder, and its cause is split before any code is written for
it (levers.md REQ-LEV-04).

## 7. The I001 rule

### 7.1 Measured cause

- The rule pack costs +2.279 billion Ir on fastapi at one worker, 27.2% of the gap (REPORT.md:52). I001 alone is
  +0.941 billion of it, 41%: its own finishing cost is 0.413 billion Ir on the c63 pack and 1.354 billion on build
  139's,
  with its 587 findings byte-equal (REPORT.md:131).
- The cost is evaluation, not fill: evaluation outside the kernels +627 M, kernels +178 M, screen +107 M, fills +21 M.
  The top functions are `partition_point` binary searches (50 M), `take_col`, `keyed_size` and `ksel_run_` (80.5 M
  against 7.9 M) (REPORT.md:131).
- The bead's own measurement (ryo-fmx3.1.16.13), one worker: I001 alone on fastapi 0.22 -> 0.455 s; fastapi
  2.20/2.27/2.17 -> 2.47/2.52/2.41 s; dagster 18.2/15.1/15.0 -> 19.6/20.0/18.3 s. Its suspects: whole-file regex scans
  and the comment-by-import cross joins.

### 7.2 The faster code

None that can move. The fast form is the c63 pack's I001 text over Python-only import relations (`import-head`,
`import-alias-parts`, `import-line-comment`), deleted on purpose in `e5b19f2cad`; build 139's text uses the general
forms (`24fe47f825`, `rules/I001/query.ryoql`, 333 lines). The accepted direction is the bead's and levers.md L29's:
the rule text comes first, general (never named for a rule), then general levers. The builder writes the text new from
this section.

### 7.3 What the builder of benchmarks does

- In inline_skipped move start_line equality into the join key beside file. Keep the byte-order predicate.
  For that binding restrict the skip-line regex to comments whose (file, start_line) occurs in import_positions.
  Keep skip_positions for other consumers and file-wide skip_file and off/on directives over all comments. Preserve
  multiline and final-line predicates and suppression observation. Require all cases.toml expected results and spans,
  Ruff parity and 587 byte-equal fastapi findings. Move benchmarks/moves.tsv:1225.

### 7.4 Target

<table>
<tr><th>Line</th><th>Build 139</th><th>Target</th><th>Source</th></tr>
<tr><td>I001 minus F631 on control driver, fastapi</td><td>1,354 M Ir</td><td>413 M Ir</td><td>REPORT:131</td></tr>
<tr>
<td>I001 alone on fastapi, one worker</td>
<td>0.455 s</td>
<td>0.22 s (the bead's DONE WHEN)</td>
<td>bead ryo-fmx3.1.16.13</td>
</tr>
<tr>
<td>Gate cells</td>
<td>Python CPU at one worker (fastapi, dagster first)</td>
<td>better than build 139 beyond NF</td>
<td>gate-outcome.md section 8.4</td>
</tr>
</table>

Use an isolated evidence layout with empty one-rule outputs. From its build directory with TIP_PYTHON_PACK the
absolute candidate pack, run:

```bash
set -eu
E=/workspaces/ryo-poc-evidence/next/build
export GATE_CONFIG="$E/join-split/gate-paths-1cpu.conf" TIP_PYTHON_PACK
j=$(mktemp -d "$E/one-rule.XXXXXXXX")
cp -R "$E/join-split/scripts" "$j/scripts"
for rule in I001 F631; do python3 -I "$j/scripts/js-one-rule-cg.py" fastapi "$rule"; done
r="$j/runs/one-rule"
cmp "$r/fastapi-I001/c63/findings.jsonl" "$r/fastapi-I001/tree139/findings.jsonl"
test "$(wc -l < "$r/fastapi-I001/tree139/findings.jsonl")" -eq 587
for arm in c63 tree139; do
  for rule in I001 F631; do grep -Fx 'rc 0' "$r/fastapi-$rule/$arm/cg.done"; done
  awk '/^summary:/ {v[++i]=$2; n++} END {if(n!=2) exit 1; print v[1]-v[2]}' \
    "$r/fastapi-I001/$arm/trace.cg" "$r/fastapi-F631/$arm/trace.cg"
done
python3 - "$j" <<'PY'
import json, os, sys
from pathlib import Path
j = Path(sys.argv[1])
sys.path.insert(0, str(j/'scripts'))
import price
pack, req, _ = price.inputs('fastapi', j)
request = json.loads(req.read_bytes())
request['selected_rules'] = ['I001']
req.write_text(json.dumps(request))
PY
RAYON_NUM_THREADS=1 taskset -c 4 /usr/bin/time -f %e -o "$j/wall" \
  "$IMAGES/vec" "$TIP_PYTHON_PACK" "$j/request.json" "$j/findings.jsonl"
cmp "$j/findings.jsonl" "$r/fastapi-I001/tree139/findings.jsonl"
```

Require rc 0 in all four cg.done files. Compare I001 findings between packs, 587 byte-equal. In each arm subtract
F631 summary Ir from I001 summary Ir on the same historical funnel driver, fastapi request and CPU. Separately time
the candidate one-worker I001-only workload and run §0.3 parity.

### 7.5 Must not lose

Section 0.3. The text stays general: no rule-shaped fact, no named relation added for I001.

### 7.6 Not settled

- Python import relations as named relations a language declares (owner D2 made that route for `indent-region` and
  `mention`): not proposed. The import relations were deleted on purpose (`e5b19f2cad`), and whether a language may
  declare them on the named path is the owner's call. The measurement puts I001's cost in evaluation, so the rule text
  is the first fix.
- The general levers after the text (a keyed join chosen by plan, a prepared regex in operators; levers.md L29 (b), (c))
  stay levers. If the text alone does not reach the target, the gate records the measured remainder.
- languages/spec.md and domain/relations/spec.md keep whole fills. M49 defers only demand narrowing. The measured
  regression belongs to this build's benchmark query rewrite.

## 8. When the build is done

Record each landed upgrade, measured effect, target and verdict. Only diagnostic residuals in §§2.6, 3.6, 5.6, 6.6
and 7.6 may remain. Rerun invalid windows. A floor breach fails landing. Each missed outcome is OWED with its own
performance bead. A diagnostic remainder cannot close an undelivered upgrade.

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
