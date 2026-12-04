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

| Key | Path (under `$E = /workspaces/ryo-poc-evidence/next`) | What it is |
|---|---|---|
| REPORT | `build/join-split/REPORT.md` | the measured split of the join loss: Callgrind instructions (Ir), fastapi, one worker, build 139 against the pre-join control `5e10c3cbd`, both on build 139's rule pack, findings byte-identical |
| BYFILE | `build/join-split/out/fastapi-1cpu-driver-by-file.md` | the same split by engine function |
| SCOPE | `build/join-split/GAINS-SCOPE.md` | where each upgrade's code is, what it was measured on, what cannot be moved |
| T1 | `build/ports/stage2/trial-1/summary.txt` | the start-up clocks of build 139's admission |
| WP | `build/one-engine/WORKERS-PRICE.md` | the frozen prepared set's port notes |
| PREP | `build/redo-fills/runs/p7/p8run-fastapi-10.err:16`, `p8run-fastapi-1.err:15` | the tip's `prep=` counter at ten workers and at one |
| R | `/workspaces/idiomatic-public-benchmark` (read only) | the code: build 139 `2a207464c`, the control `5e10c3cbd`, the frozen set `89d13a19ee` |

### 0.2 What this page settles, and what it overrides

- This page is the agreement for the mechanisms it names. Where a crate's `spec.md`, `sheet.md`, `brief.md`,
  `moves.tsv`, `tests.tsv` or `api.txt`, or [mechanisms.md](mechanisms.md), says a named mechanism moves as build 139
  has it (M8, M9, M10, M11, M14, M48; operators decision 18, the owner's D1), this page wins for the parts it names.
  The PM folds each changed row into those pages; a builder who meets a conflict builds to this page and notes it in
  `build-notes.md` (BUILD.md section 6).
- D1 (a node's bound record made at its first ask, once per worker) and M8 (a worker binds a language at its first
  file) are build 139's way, applied because the owner had not followed the question ("1. im not folowing"). Section 4
  supersedes both for the records it names; everything else in D1 and M8 stands.
- Moves rows below are written in `moves.tsv` form. The crates' own `moves.tsv` files are not edited for them: a
  builder adds each row of its crate to the work it does, and the leak review reads these rows beside the crate's file.
- A listing line written here replaces the `api.txt` line it names before the builder's B2 check runs.
- Every figure is one already measured and cited. Where a measurement does not exist, the section says so.

### 0.3 What no upgrade may lose

| Hold | Figure | Checked by |
|---|---|---|
| The Tastemaker check's gain from the join | the real check (Root) at 35,393,101,848 Ir against the control's 38,181,567,215: 7.3% fewer (REPORT.md:136); its cause is the many-request driver's evaluation and set-up (REPORT.md:139-148). No upgrade may drop a reuse between `lint` calls (owner D4, mechanisms.md M19) | `price-line-run.py` on `root` (benchmarks S8), no more than build 139's Ir; the replay image's cells by the gate rule |
| Answers | findings identical on every bench; Ruff, Oxlint and Clippy parity unchanged | `$P/short-check.sh`, `$S/three-scores.py` |
| Every cell | no bar cell worse than build 139 beyond its noise floor | `gate-compare.py` (gate-outcome.md section 6) |

### 0.4 The upgrades and their crates

| # | Upgrade | Crates | Listing lines |
|---|---|---|---|
| 1 | The per-file screen filter | application/screen | none |
| 2 | One plan per load, one lowering | domain/plan, domain/programs, domain/operators, application/execute | comment lines only (section 2.3) |
| 3 | One admission, and the start-up work before the first file | inbound/lint, domain/programs, domain/plan | none |
| 4 | The prepared set shared by every worker | application/execute, domain/programs, domain/operators, application/screen | execute api.txt:174 and one new line; programs api.txt:113; operators api.txt:38 and :103 |
| 5 | The file-existence lookups once per run | languages (python), outbound/corpus, inbound/lint | none |
| 6 | The index builds | domain/table, domain/operators | none |
| 7 | The I001 rule | benchmarks (the Ruff pack) | none |

## 1. The per-file screen filter

### 1.1 Measured cause

- The pair screen costs +1.00 billion Ir on fastapi at one worker, 16.4% of the driver's gap (REPORT.md:79).
  `File::pass` runs 2,788,229 times against the control's 350,349; `pass_miss` adds 2,477,722 calls; `nodes_miss` runs
  1,337,889 times against 922,302. The row "The pair screen" is 1,455,145,815 Ir in the control and 2,222,024,569 in
  build 139 (REPORT.md:61).
- Build 139 marks each live binding's roots per file in `Checks::exclude` (`2a207464c:crates/ryo/crates/executor/src/
  check_session/pairs.rs:168`) and proves them pair by pair. The control first rejects rules by a per-file kinds and
  words bitmap: of 517,902 rule-files, 24,230 stay alive, and only those reach the same checks (REPORT.md:121).

### 1.2 The faster code

`5e10c3cbd:crates/ryo/crates/engine/benches/vec/file_skip.rs:1-154` (`Skip`), called from
`5e10c3cbd:crates/ryo/languages/python/benchmarks/vec/bench.rs:1627` (built once per run) and `:1798-1818` (per file).

- `Skip::new` (:29-91) stores every rule's kinds-and-fields clauses and word clauses once, flat, with a clause shared
  by many rules stored once.
- `Skip::file` (:96-103) tests each distinct kinds-and-fields clause once per file against the file's kinds and fields
  bitmaps.
- `Skip::alive` (:107-114) keeps a rule only when every one of its clauses holds.
- `Skip::words_alive` (:117-153) tests a rule's word clauses only for a rule the kinds keep, each distinct word clause
  once per file (a memo stamped by the file).
- Only alive rules reach the pair checks (`program.file(.., &mut alive, ..)`, bench.rs:1818).

### 1.3 What the builder of application/screen does

- `Screens` (made by `prepare_screens`, screen api.txt:37) holds the flat clause tables of `Skip::new`, built from the
  clauses build 139's `Clauses` computes (`pair_skip.rs`, screen moves.tsv:71-74). `ScreenScratch` holds the per-file
  answers (`held`, the word memo).
- `Clauses::contents` (screen api.txt:89) runs the filter first: the file's kinds from `ScreenFile::tree()` and
  `TreeRead::kinds_present` (screen api.txt:104; domain/tree api.txt:63), its words from `ScreenFile::words`
  (screen api.txt:105). A rule the filter rejects gets `Verdict::Skip` and is not marked by `Checks::exclude`; the rest
  go on exactly as build 139 screens them.
- Rows (moves.tsv form):

```tsv
5e10c3cbd	crates/ryo/crates/engine/benches/vec/file_skip.rs	1-154	crates/ryo/crates/application/idiomatic-sh-ryo-screen/src/domain/clauses/file_skip/value.rs	rewritten	the per-file filter: distinct kinds-and-fields clauses tested once per file, a rule alive when all its clauses hold, word clauses memoized per file; the flat tables live in `Screens`, the per-file answers in `ScreenScratch`
5e10c3cbd	crates/ryo/languages/python/benchmarks/vec/bench.rs	1627,1798-1818	crates/ryo/crates/application/idiomatic-sh-ryo-screen/src/inbound/use_cases/screen/use_case.rs	rewritten	the call site: per file, kinds and fields present, `file`, `alive`, `words_alive`, before the pair checks; only alive rules reach them (no Python name: kinds, fields and words come through `ScreenFile`)
```

- Build 139's row screen moves.tsv:20 (`pairs.rs` 168-352) stays; its `contents` calls the filter before
  `Checks::exclude`.
- Listing lines: none. The calls that carry it are listed (screen api.txt:37, :89, :104, :105).

### 1.4 Target

| Line | Build 139 | Target | Source |
|---|---|---|---|
| fastapi one worker, row "The pair screen" (`price-root-split.py`) | 2,222,024,569 Ir | the control's 1,455,145,815 Ir | REPORT.md:61 |
| `File::pass` calls, fastapi | 2,788,229 | the control's 350,349 | REPORT.md:79 |
| Gate cells | Python CPU at one worker, ten-worker wall (gate-outcome.md section 8.4) | better than build 139 beyond NF | gate-outcome.md section 8.4 |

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
- RUF100 is lowered alone with its 410 producers: 64 ms of Python start-up (T1:3-4).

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
  its producers are read from that lowering by ordinal (`ObservationProducer { rule, output }`, plan api.txt:40), not
  pushed as text and lowered again (`query_parts`, lower.rs:90-115). This is lever L3 and M11's draft form ("named by
  rule id without text, each parsed once").
- **domain/programs.** The merge (`Lower::logical`, plan api.txt:32) and `Prepare::prepare` run once per call and
  language, on the owner, before the workers start (section 4 shares the result), not per worker at its first file.
  The file-local path evaluates the one merged plan; `BoundPrograms::plan()` (programs api.txt:96) is that plan.
- **application/execute.** One evaluator per worker over the shared plan (execute decision 22); no `Exec::new` per
  visit (`check_session.rs:989-990`). Per file, the steps of the one plan are made once and read by every rule that
  shares them, as `finisher.rs:150-179` does.
- **domain/operators.** `Prepare::prepare` is called once per call and language; what it makes changes only as section
  4.3 says.
- Rows (moves.tsv form). The faster commit is the model for the file-local path; build 139's rows keep their sources:

```tsv
5e10c3cbd	crates/ryo/crates/engine/benches/vec/lower.rs	193-210	crates/ryo/crates/domain/idiomatic-sh-ryo-plan/src/lower/service.rs	rewritten	the model: a load's rules lowered once, a rule with observations in its batch, its producers read from the same lowering by ordinal (L3); replaces the second lowering of `query_parts` (2a207464c lower.rs:90-115, plan moves.tsv:93)
5e10c3cbd	crates/ryo/crates/engine/benches/vec/finisher.rs	50-62,150-179	crates/ryo/crates/application/idiomatic-sh-ryo-execute/src/inbound/use_cases/scan/use_case.rs	rewritten	one evaluator per worker over the call's one plan; per file one set of step buffers sized to the plan, every wanted emit evaluated against it; replaces `Exec::new` per visit (2a207464c check_session.rs:989-990)
2a207464c	crates/ryo/crates/executor/src/check_session.rs	951-958,975-991	crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src/bind/service.rs	rewritten	the merge (`merged.add`, `merged.finish`) and `Prepare::prepare` once per call and language on the owner (upgrades.md sections 2 and 4), not per worker at its first file; replaces the note of programs moves.tsv:40
```

- Listing lines (comments only; no signature changes). Programs api.txt:11-12 becomes:

```text
# parse and lower once per load, `logical` and `prepare` once per rule at load (each rule's own plan, `Programs::plan`)
# and once per call and language (the merged plan, `Bind::bind`, shared by every worker), and keeps what they made.
```

  Operators api.txt:102 becomes:

```text
#   - prepared once per call and language, on the owner before the workers start (upgrades.md sections 2 and 4), with the call's dictionary (`Prepare::prepare(.., &mut impl Intern)`); one plan shared by every worker
```

  The crates that read these lines: execute (calls `Bind::bind` through `ScanWorkers::share`) and lint (calls `share`
  once per call; no lint line changes).

### 2.4 Target

| Line | Build 139 | Target | Source |
|---|---|---|---|
| fastapi one worker, row "Lowering and plan admission" | 1,470,823,231 Ir | the control's 544,088,380 Ir | REPORT.md:60 |
| `SharedSteps::append` calls, fastapi | 282,041 | the control's 0 (the part left by the split, section 2.6, is recorded) | REPORT.md:80 |
| `expansion::lets` calls at zero files | 594,731 | the control's 272,001 | REPORT.md:117 |
| Gate cells | Python start-up, Python CPU at one worker | better than build 139 beyond NF | gate-outcome.md section 8.4 |

### 2.5 Must not lose

Section 0.3. The Tastemaker check's evaluation gain comes from its plan reuse across requests (REPORT.md:148): the
merged plan of a call is made once and the lint session's reuse between calls (owner D4) stays.

### 2.6 Not settled

- The per-rule split itself. The control has none; dropping it changes plan's `PlannedRule.steps` and `Plan` (plan
  api.txt:107, :87) and every reader of a rule's own steps (screen's cut mapping through `BoundPrograms::node`, the
  cross-file run's `Programs::plan(rule)`). No session-driver code drops it and no line for it is agreed, so this build
  keeps the split as listed. The instruction remainder (`SharedSteps::append` calls) is recorded at the gate as the
  measured reason.
- One plan across module catalogs (equal steps as one node, programs decision 7): no code anywhere (SCOPE gain 3e).

## 3. One admission, and the start-up work before the first file

### 3.1 Measured cause

- Zero-file start-up on fastapi's pack: build 139 2,934,340,297 Ir against the control's 700,471,502 on the same pack,
  4.19 times (REPORT.md:100-104); recorded 74 -> 296 ms (REPORT.md:15).
- T1:3, one worker, instrumented clocks: lowering of the 412 rules in one batch 95-98 ms; RUF100 lowered alone 64 ms
  (section 2); per-rule typing in `Admission::prepare`/`file_steps` 103 ms; partition 21 ms (fixed there); an empty epoch
  19 ms.
- Build 139 admits twice: the SDK's `admit` re-shapes each request per round and `epoch` counts an observation epoch
  every round, even an empty one (`2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:374-394`,
  `:477-725`); the executor admits again per program and host schema, building a throwaway evaluator per rule to type
  its file steps (`executor/src/check_session/replay/batch.rs:149-213`, `:195-204`) (SCOPE gain 2a).

### 3.2 The faster code

No commit holds one admission on the session driver (SCOPE gain 2a). The old Python driver admits once
(`5e10c3cbd:crates/ryo/crates/engine/benches/vec/reader_run.rs:144-200`): it reads the request, lowers the pack once and
declares the bases on one run. It served one request and no host tables, so it is the model, not a source. The design
the owner accepted is the bead's (ryo-fmx3.1.13.19): "one admission, with those three causes and a clock that splits
admission (lowering, typing, partition)"; T1:4 names the parts; M48's draft column reads "one admission: lint loads once
per call and the SDK's second admission goes". Owner, on M48: "sure whatever those look fine"; and on the order: "i
thought we were aligning on moving the speed upgrades in right off the bat". The builders write it new from this
section.

### 3.3 What the builders do

- **inbound/lint** (lever L1). `LintUseCase::lint` (lint api.txt:32) admits each call once: one `LoadRequest` per call
  (lint moves.tsv:12), no re-shape of each request per round, and no observation epoch for a round with no requests.
- **domain/programs** (lever L2). `Load::load` (programs api.txt:27) computes each rule's admission flags
  (`Programs::admission`, :65) from plan's cut and slice, with the file steps typed from the shapes plan's lowering
  carries (plan moves.tsv:99, :111). It builds no throwaway evaluator per rule.
- **domain/plan.** The partition (`batch.rs:149-204`, plan moves.tsv:111) reads shapes from `OperatorCatalog::shape`, as
  its row says; no `exec.schema` call.
- Rows (moves.tsv form; build 139 is the source, the notes change):

```tsv
2a207464c	crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs		crates/ryo/crates/inbound/idiomatic-sh-ryo-lint/src/inbound/use_cases/lint/use_case.rs	rewritten	LintUseCaseImpl<E: LintEnv>: one admission per call (upgrades.md section 3, lever L1): one `LoadRequest` per call, no per-round re-shape into a `RoundRequest`, an observation epoch counted only for a round with requests; replaces the note of lint moves.tsv:10
2a207464c	crates/ryo/crates/executor/src/check_session/replay/batch.rs	205-238	crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src/load/service.rs	rewritten	the admission flags computed once at load from plan's cut and slice and the call's host declarations, the file steps typed from plan's shapes; no throwaway evaluator per rule (2a207464c batch.rs:195-204) (upgrades.md section 3, lever L2); replaces the note of programs moves.tsv:43
```

- Listing lines: none (SCOPE gain 2c).

### 3.4 Target

| Line | Build 139 | Target | Source |
|---|---|---|---|
| Zero-file start-up, fastapi's pack | 2,934,340,297 Ir | the control's 700,471,502 Ir (sections 2 and 3 together) | REPORT.md:100-102 |
| The empty epoch | 19 ms | 0 | T1:3 |
| Per-rule typing at load | 103 ms | the part left in the new tree, recorded (section 3.6) | T1:3 |
| Gate cells | Python start-up on the four Python benches; the TypeScript and Rust start-up cells held | Python start-up better than build 139 beyond NF | gate-outcome.md section 8.4 |

### 3.5 Must not lose

Section 0.3. Lint's reuse of admissions per program and host schema between calls (owner D4 part 2, mechanisms.md
M19) stays: one admission per call never means admitting again on the next call.

### 3.6 Not settled

- How much of the 103 ms of typing is left once plan's lowering carries shapes (plan moves.tsv:99, :111): not checked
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

- **application/execute.** `ScanWorkers::share` (execute api.txt:52) builds the frozen set once per call, before lint
  spreads the jobs: for each language the call's jobs read, it binds the call's rules once into one call-level
  dictionary seeded from `Programs::symbols()`, freezes it (`Dictionary::freeze`, symbols api.txt:49), and prepares the
  screens once. `open` (api.txt:53) reads `&Shared`, seeds the worker's dictionary from the frozen one
  (`Dictionary::seeded`, symbols api.txt:50, the copy the prototype measured; M12 stands) and keeps the job's rules
  (`JobRules`) to restrict what the worker runs. The shared parts are the prototype's: the bound programs (section 2's
  merged plan), the screens, and the records of the operators bullet below.
- **domain/programs.** `Bind::bind` (programs api.txt:83) is called once per call and language by `share`, over the
  rules of every job of that language (the prototype's nodes reachable from the selected emits, worker.rs:49-56).
  `BoundPrograms` is read by every worker by reference, so it is `Send + Sync`.
- **domain/operators.** `Prepare::prepare` (operators api.txt:36), run once per call and language, also makes the
  records the prototype shares: the shapes of every node, each matcher-free select record and its kernel recipe (build
  139's `ksel_prep`), static file tests and compiled literal patterns. They are held in `PreparedProgram` (already
  `Send + Sync`, api.txt:103) and read by every worker's `FileBuffers`. A select with a regex binds at its first ask in
  each worker, and every other record of operators decision 12 stays first-ask per worker, as D1 says. A record whose
  making fails is not kept, so the file that reaches its node faults as in build 139.
- **application/screen.** `prepare_screens` (screen api.txt:37) runs once per call and language with the call-level
  dictionary; `Screens` is already `Send + Sync`. Mechanism M14 is superseded: screens are prepared once per call and
  language.
- **What is not moved, and why.** Shared constant tables: the prototype copies every column into each worker
  (`Stored::local`, constants.rs:74-93), which PATTERN.md 6.8 and gate-nocopy.md forbid outside table and store, and
  store's `Table` is not `Send`. Constant tables stay first-ask per worker (D1). The word dictionary as a layer, not a
  copy (lever L8): not part of what was measured.
- Rows (moves.tsv form). The prototype's types (`Finisher`, `Run`, `Exec` with `Rc<Schema>`) are not build 139's, so
  each row is rewritten with the prototype as the model (a cherry-pick failed on 19 of 20 commits, WP:61):

```tsv
89d13a19ee	crates/ryo/crates/engine/benches/vec/finisher/worker.rs	34-92,96-158	crates/ryo/crates/application/idiomatic-sh-ryo-execute/src/inbound/use_cases/scan/use_case.rs	rewritten	`ScanWorkers::share` builds the frozen set once per call (bind, screens, call-level dictionary frozen); `open` reads `&Shared` and seeds the worker's dictionary from it; replaces the notes of execute moves.tsv:16-17
89d13a19ee	crates/ryo/crates/engine/benches/vec/finisher/worker.rs	49-56	crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src/bind/service.rs	rewritten	`Bind::bind` once per call and language over the rules of every job of that language; replaces the per-worker bind of programs moves.tsv:39-41
89d13a19ee	crates/ryo/crates/engine/benches/vec/finish/worker_schemas.rs	97-163	crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/prepare/service.rs	rewritten	shapes, matcher-free select records and kernel recipes made once in `Prepare::prepare` and held in `PreparedProgram`; a select with a regex left to each worker's first ask; a failing record dropped so the visit keeps its error
89d13a19ee	crates/ryo/crates/engine/benches/vec/finish/worker_patterns.rs	16-45	crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/prepare/service.rs	rewritten	each literal regex and glob of the plan compiled once in `Prepare::prepare`; a worker clones the compiled pattern at its first use
```

- Listing lines. Execute api.txt:174 becomes the first line below, and the second is added beside it (the frozen
  set is a listed type, since the associated type of a public impl is public). Consumers: inbound/lint (calls `share`
  and `open`, names `Shared` only through the trait) and the edges (compose `ScanUseCaseImpl`).

```text
/// The call's frozen prepared set: the bound programs, the screens and the frozen dictionary, read by every worker.
pub type ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl::Shared<'p> = ryo_execute::FrozenScan<'p>
/// One call's frozen prepared set; `Sync`, made once by `share`, borrowed by every `open`.
pub struct ryo_execute::FrozenScan<'p>
```

  Programs api.txt:113 becomes the line below. Consumer: application/execute (every worker reads `BoundPrograms` by
  reference).

```text
# Programs and BoundPrograms are Send + Sync and Programs' Clone shares; auto traits are not listed by the generator, so a compile-time assertion
```

  Operators api.txt:38, its bullet becomes the line below; api.txt:103 becomes the second. Consumers: domain/programs
  (calls `Prepare::prepare`) and application/execute (workers read the plan).

```text
#   - makes the node graph, shapes, summaries, demands and subject scopes, and the records every worker shares (each matcher-free select record and its kernel recipe, static file tests, compiled literal patterns; upgrades.md section 4); every other bound record (a select with a regex, constant tables, filters, join keys, the rest of decision 12) is made by the driver at the node's FIRST ASK, once per worker, and kept in the worker's `FileBuffers` across files
#   - Send + Sync; holds the node graph, each node's call, shape, gate, summary, subject scope and the demands, and the shared records of upgrades.md section 4; every other node's `PreparedStep` is made at the node's first ask and kept in the worker's `FileBuffers` (decision 18); main's fields stay private
```

### 4.4 Target

| Line | Build 139 | Target | Source |
|---|---|---|---|
| `requirement_bindings` on fastapi at six shards | 2,472 | 412, as at one shard | REPORT.md:92 |
| fastapi Ir at six shards against one | +3.98 billion (+24.4%) | equal within the gate's G1 spread | REPORT.md:92 |
| fastapi `prep=` at ten workers | 1.637 CPU-s | the one-worker 0.351 CPU-s | PREP; SCOPE gain 1b |
| `open_counters().requirement_programs` | per worker | equal at one and ten workers | execute api.txt:73-74; SCOPE gain 1d |
| Gate cells | ten-worker wall, CPU and heap on the eight benches | better than build 139 beyond NF; the prototype's ten-worker walls 0.276 / 0.842 / 1.090 / 1.668 s (fastapi, Django, pandas, dagster; W121, pool-py, which also carries sections 1 to 3 and the c63 pack) | gate-outcome.md section 8.4 |

### 4.5 Must not lose

Section 0.3. The frozen set is one call's; the lint session's reuse between calls (D4 part 2) stays, so the
Tastemaker check's many calls each share their own set and still reuse what build 139 reuses.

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
- **outbound/corpus.** `CorpusPort::observe_entry` (corpus api.txt:48) holds build 139's `physical` memo (corpus
  api.txt:195). It keeps it in a hash map keyed by the path's text, as the control's `classified` map, and sorts the
  observed entries once when `observed` reads them for the receipts.
- **inbound/lint.** Its private `FileProject` bridge (lint api.txt:294-297) answers the given overlay first, then
  `observe_entry`, as listed; it adds no lookup of its own.
- Rows (moves.tsv form):

```tsv
5e10c3cbd	crates/ryo/languages/python/benchmarks/vec/provider_packaging.rs	196-232	crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/project_namespace/service.rs	rewritten	`classify` skips the probes of a dotted path under a root where its parent's directory answered Absent (:202-205, :210); Unknown is probed as build 139 does; replaces the signature-only row of languages moves.tsv:266 for this function
5e10c3cbd	crates/ryo/languages/python/benchmarks/vec/provider_packaging.rs	196-232	crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus/src/outbound/corpus/adapters/ignore/adapter.rs	rewritten	the `observe_entry` memo kept in a hash map keyed by the path's text (the control's `classified` map form), the observed entries sorted once when `observed` reads them; with corpus moves.tsv:25 (2a207464c project.rs 584-628)
```

- Listing lines: none.

### 5.4 Target

| Line | Build 139 | Target | Source |
|---|---|---|---|
| `observe_entry` (build 139's `Environment::physical`), fastapi one worker | 693.3 M Ir, 1,586,312 calls | the control's 0 Ir for the environment; the part left is recorded (section 5.6) | REPORT.md:81 |
| python `project_namespace`, fastapi one worker | +154.0 M Ir over the control | the control's | REPORT.md:81 |
| Gate cells | Python CPU at one worker | better than build 139 beyond NF | gate-outcome.md section 8.4 |

### 5.5 Must not lose

Section 0.3. The project-namespace-membership rows are identical: the skip applies only where the parent's directory
answered `Absent`.

### 5.6 Not settled

The control's memo is per run and keyed by the dotted path, held by the provider. In the new tree a language reads the
project only through `FileProject::entry` (outbound/language api.txt:213), handed per visit; no listed line gives a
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

- **domain/table.** `ColumnIndex::from_keys` (table api.txt:122; table moves.tsv:44) moves as it is.
- **domain/operators.** The keyed kernels call it as build 139 does. Nothing new is built for this section.
- **The integrator** counts `from_keys` calls and Ir on fastapi with `js-callers.py` and `price-root-split.py` once
  sections 1 and 2 are in.
- Rows: none. Listing lines: none.

### 6.4 Target

| Line | Build 139 | Target | Source |
|---|---|---|---|
| `ColumnIndex::from_keys`, fastapi one worker | 548,984,111 Ir, 109,162 calls | the control's `Index::build`, about 391 M Ir | BYFILE:91; REPORT.md:83 |
| Gate cells | Python CPU at one worker | better than build 139 beyond NF | gate-outcome.md section 8.4 |

### 6.5 Must not lose

Section 0.3.

### 6.6 Not settled

The cause of the extra calls is not split further than section 6.1 states. If the calls stay above the control's once
sections 1 and 2 are in, the gate records the measured remainder, and its cause is split before any code is written for
it (levers.md REQ-LEV-04).

## 7. The I001 rule

### 7.1 Measured cause

- The rule pack costs +2.279 billion Ir on fastapi at one worker, 27.2% of the gap (REPORT.md:52). I001 alone is
  +0.941 billion of it, 41%: its own finishing cost is 0.413 billion Ir on the c63 pack and 1.354 billion on build 139's,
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

- Rewrites I001's query text over the general relations it reads today, so that its evaluation, not its fill, costs
  less, starting with the bead's two suspects. No relation, operator or engine code is added for it (levers.md REQ-LEV-05;
  owner: "we dont want an engine built around rules we're benchmarking on").
- I001's cases (`rules/I001/cases.toml`) and the Ruff parity hold; its 587 findings on fastapi are byte-equal.
- Row (moves.tsv form), in place of the path-only move benchmarks moves.tsv:1131 makes of this file:

```tsv
2a207464c	crates/ryo/languages/python/benchmarks/linters/ruff/rules/I001/query.ryoql		crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff/rules/I001/query.ryoql	rewritten	I001's text rewritten for its evaluation cost over the same general relations (upgrades.md section 7): findings byte-equal, cases and Ruff parity unchanged
```

- Listing lines: none.

### 7.4 Target

| Line | Build 139 | Target | Source |
|---|---|---|---|
| I001's own finishing cost, fastapi (`--finish-rules I001` form) | 1,354 M Ir | the c63 text's 413 M Ir | REPORT.md:131 |
| I001 alone on fastapi, one worker | 0.455 s | 0.22 s (the bead's DONE WHEN) | bead ryo-fmx3.1.16.13 |
| Gate cells | Python CPU at one worker (fastapi, dagster first) | better than build 139 beyond NF | gate-outcome.md section 8.4 |

### 7.5 Must not lose

Section 0.3. The text stays general: no rule-shaped fact, no named relation added for I001.

### 7.6 Not settled

- Python import relations as named relations a language declares (owner D2 made that route for `indent-region` and
  `mention`): not proposed. The import relations were deleted on purpose (`e5b19f2cad`), and whether a language may
  declare them on the named path is the owner's call. The measurement puts I001's cost in evaluation, so the rule text
  is the first fix.
- The general levers after the text (a keyed join chosen by plan, a prepared regex in operators; levers.md L29 (b), (c))
  stay levers. If the text alone does not reach the target, the gate records the measured remainder.
- The pages that name "a fill narrowed by the plan's `Demand`" as the fix (perf row 3, languages spec.md, relations
  spec.md, mechanisms.md M49) are not supported by the measurement (fills +21 M of I001's +941 M); this section wins.

## 8. When the build is done

The build is done only when each section above has landed with its measured effect on its target line and cells, or
this page records the measured reason it could not (the remainders named in sections 2.6, 5.6, 6.6 and 7.6). The
integrator records each result under its section's target table at the gate (BUILD.md sections 2 and 5;
gate-outcome.md section 8.7).
