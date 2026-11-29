RESHAPE
BEADS: ryo-fmx3.1.13.23.4.169

# Scope: trial build of domain/operators from its work order alone, against the contract stubs

A trial builder builds `crates/ryo/crates/domain/idiomatic-sh-ryo-operators` in `/workspaces/ryo-trial-operators` (branch `claude/trial-operators` at
2a207464c, throwaway, never pushed) from the work order alone: `domain/operators/{brief.md, moves.tsv, tests.tsv, api.txt}` and what they cite. Its
dependencies are the stub crates `checks/stub-workspace.py` writes. The code is thrown away; the product is `domain/operators/trial.md`: every choice
the work order left open with the exact fix (not applied), the moves rows that did not apply, the api lines that did not compile, the tests by status,
and clock time. The owner approved the run on 29 Nov ("Yeah do them").

**Reshaped in three ways (2.0-2.3 give the detail):**
1. **A clock cap and a phase order.** The work order is the largest in the plan: 876 moves rows (401 rewritten), 394 listing lines, 246 tests, from
   main's 461-file operators crate plus derived's 103 files (44,988 lines, `git archive f4ae3bd802 .. | wc -l`) and build 139's executor. A complete
   build is the operators rebuild itself, about two to three builder-days (estimate: unverified). The trial's value is front-loaded: the listing and the
   rewritten rows are where open choices hide. So the builder works in a pinned phase order, writes `trial.md` at every phase end, and stops at a cap
   (PM decision 1; recommended 8 hours). What it did not reach is counted as NOT-REACHED, never guessed.
2. **A frozen snapshot.** The work order is being edited by another session (the evidence repository shows `api.txt`, `brief.md`, `moves.tsv`,
   `sheet.md`, `summary.md` and `tests.tsv` of domain/operators modified and uncommitted now). The trial copies the contracts folder once at its start
   and builds, generates its stubs and checks its listing from that copy, so its findings name lines that do not move under it.
3. **Relations is not a dependency.** The launch lists table, symbols, relations, tree and measure. The work order's `IMPORTS:` is "table, tree,
   symbols, measure" (sheet.md:916), and brief item 8 says "DO NOT ... import relations". The trial follows the work order; the relations stub is
   generated (the generator writes every crate) but not depended on.

Inputs read: the PM's launch message; `domain/operators/{brief.md, api.txt (header, :375-380, :455-513, :516), moves.tsv (header, tallies),
tests.tsv (header, tallies), sheet.md (:4, :534, :557, :916, PROFILING 29 Nov)}`; `checks/stub-workspace.py` (docstring, FOLDERS, EXTERNAL),
`checks/listing-diff.py` (docstring), `stub-compile.md` (section 1); the generated stubs at `/workspaces/idiomatic-target/ryo-contract-stubs`;
`/workspaces/ryo-hooks/.claude/hooks/guard_shell.py`; `/workspaces/idiomatic-internal/.claude/agents/review-criteria.md`. Code read only.

**Facts the procedure rests on** (verified now unless marked):
1. **Counts.** api.txt has 394 non-comment lines before `# NO LONGER PUBLIC` (api.txt:516); moves.tsv has 876 data rows (564 from f4ae3bd802, 272 from
   2a207464c, 40 new); tests.tsv has 246 (55 carried, 165 restated, 25 new, 1 dropped). By destination concept, moves: operator_catalog 330,
   run 132, compare 71, prepare 49, kernels 12, stops 5, crate files 19, left behind 258.
2. **The stubs are deterministic and self-contained.** Two runs of `stub-workspace.py` into two folders give byte-identical trees (run now, 1.7 s,
   "30 crates, 1069 definitions, 407 impls"). Each stub manifest is plain (no workspace inheritance; `idiomatic-sh-ryo-table`'s has no dependencies),
   and the generator copies `STUB_LOCK` in as the workspace's Cargo.lock. Stub bodies are `todo!()` (generator docstring).
3. **The stubs have no `fixtures` feature and no table fixtures.** Table's fixture store and `fixtures/contract.rs` "sit under the `fixtures` feature,
   off this listing" (table api.txt:34), so the stub has neither; measure's stub has a `fixtures` module but no feature. The work order's dev
   dependencies (`idiomatic-sh-ryo-table` and `-measure` "with features [\"fixtures\"]", brief item 3 and 9) cannot be written against the stubs.
   The trial crate's own `fixtures` feature (its test store, run fixtures, contract cases) is built by the trial.
4. **Every external the work order allows is in build 139's lock** (`git show 2a207464c:crates/ryo/Cargo.lock`): heck 0.5.0, num-bigint 0.4.8,
   unicode-width 0.2.2, regex 1.13.1, regex-automata 0.4.18, hashbrown 0.17.1, rustc-hash 2.1.3, thiserror 2.0.20, divan 0.1.21. Offline builds resolve.
5. **What the guard lets a builder run here** (guard_shell.py:404-442, tried now by feeding each command to the guard): `cargo check -p
   idiomatic-sh-ryo-operators --manifest-path <crate>/Cargo.toml .. --target-dir /workspaces/idiomatic-check-target/ryo-trial-operators` passes, with
   `RUSTFLAGS='-D warnings'`, and with `+nightly-2026-08-01`; a `cargo check` in the stub folder into `/workspaces/idiomatic-check-target/ryo-trial-operators-stubs`
   passes; `flock /workspaces/.cargo-build.lock cargo test -p idiomatic-sh-ryo-operators .. --target-dir /workspaces/idiomatic-target/ryo-trial-operators`
   passes once the branch holds the crate (the guard requires a package the branch changes; refused today only because the crate does not exist yet).
   `cargo public-api` and `cargo rustdoc` are refused (BUILDERS_AUTHOR). A plain `rustdoc` is not cargo and is not refused.
6. **listing-diff.py takes rustdoc JSON** ("nightly `rustdoc -Z unstable-options --output-format json`, which is what `cargo public-api` reads") and an
   optional CONTRACTS_DIR (docstring), so the listing is checked from a plain nightly `rustdoc` with the externs a nightly `cargo check -v` printed.
   That the 2026-08-01 nightly's JSON format matches the parser is unverified; the stub crate's own listing is the control (2.3).

---

## 1. Should it happen

**What it gets the goal.** The rip-and-replace plan rests on work orders a builder can follow without asking (owner, 28 Nov: "sheet validates, work
order instructs"; 29 Nov: "we can't have guesses the plan needs be bulletproof up front"). No work order has been built from yet. The operators work
order is the largest and the one most rewritten by the 29 Nov passes (MOVE, PROFILING, RECHECK, RECONCILE tags on nearly every brief item). A trial
finds its open choices before the real build pays for them in review rounds, and its clock and rows-per-hour rate give the first measured estimate
of a crate build.

**Step or detour.** A step, if it is cheap: its findings become fixes to the work order, and the real build follows the fixed order. A full build
would be the real build done twice, which is the detour; hence the cap.

**Planned and in-flight work.** Another session is editing the contract sheets now. The trial does not edit them (2.2) and works from a snapshot;
its FIX lines go to the PM, who routes them to that session. The trunk stays frozen at build 139; the worktree is throwaway. The table spike C3 (bead
.168) runs beside it and shares nothing with it but the machine (the trial's cargo runs take the build lock; C3's measured runs take the quiet lock).

---

## 2. The design

The design here is the harness and the record. **This scope adds no design for the operators crate itself**: the trial measures what the work order
says, so any guidance written here would hide a gap. The builder reads this scope for the harness, boundaries and record only.

### 2.0 Behaviour (BDD), drafted first

No user-visible behaviour of the product changes. These are the trial's own outcomes; each maps to an acceptance check (section 3), and nothing new
hosts them.

```gherkin
# new (trial). Proved by the acceptance: INPUT hashes against the snapshot
Scenario: the trial builds from a frozen work order
  Given the contracts folder copied once to /workspaces/idiomatic-target/ryo-trial-operators-out/contracts at the trial's start
  When the builder reads, generates stubs and checks the listing
  Then every one of those reads is of the copy, and trial.md records the copy's sha256 of brief.md, moves.tsv, tests.tsv, api.txt and sheet.md

# new. Proved by: stubs regenerated from the snapshot and diffed; Cargo.toml dependencies parsed
Scenario: the dependencies are the generated stubs, unedited
  Given stub-workspace.py run on the snapshot into /workspaces/idiomatic-target/ryo-trial-operators-stubs
  Then the trial crate depends on exactly the table, tree, symbols and measure stubs by path, plus externals the work order lists
  And regenerating the stubs from the snapshot gives the same tree

# new. Proved by: the -D warnings check re-run; RESULT compile
Scenario: the crate compiles against the stubs
  When cargo check runs with -D warnings, all targets, feature fixtures
  Then its exit code is the one trial.md records, and RESULT compile is PASS exactly when it is 0

# new. Proved by: listing-diff.py re-run on the saved rustdoc JSON of the trial crate and of the stub crate
Scenario: the built listing equals api.txt
  Then the trial crate's listing-diff output has the same lines as the stub crate's own (empty when the tool reads this nightly's JSON cleanly)
  And RESULT listing is PASS exactly then

# new. Proved by: one TEST line per tests.tsv row, each status backed by the test log or the stub sources
Scenario: every test row has a status with evidence
  Then a PASS row's tests are "ok" in the log, a FAIL row's "FAILED", a STUB-GAP row panicked inside a stub file or names an item no stub defines
  And a DROPPED row is the tests.tsv row marked dropped, and NOT-REACHED rows are counted

# new. Proved by: MOVE lines against moves.tsv rows; the todo!() count
Scenario: every moves row is applied, not applied with a reason, or not reached
  Then the three counts sum to 876, and with nothing NOT-REACHED no todo!() remains in the crate

# new. Proved by: CHOICE and FIX lines naming lines of the snapshot
Scenario: every open choice is recorded with its fix and is not applied
  Then each CHOICE names the work-order line that left it open and what the builder picked, and each has a FIX naming the line to change and the exact text
  And no work-order file is changed by the trial
```

### 2.1 Concepts and placement

| Concept | Where it lives | Disposition |
|---|---|---|
| the work order | `build/ports/stage2/contracts/domain/operators/{brief.md, moves.tsv, tests.tsv, api.txt}` and the files they cite (sheet.md, PATTERN.md, DECISIONS.md, mechanisms.md, profiling-beads/5-operators.md, gate-outcome.md, tm-entries.md, perf-gains.tsv, other crates' api.txt where the listing names their types) | read from the snapshot `$O/contracts` only; never edited |
| the trial crate | `$W/crates/ryo/crates/domain/idiomatic-sh-ryo-operators/` | new, its own workspace root (`[workspace]` in its Cargo.toml), so build 139's `crates/ryo/Cargo.toml` and Cargo.lock are not touched; its tree is sheet 5t "Files" as the work order says |
| its dependencies | `$ST/idiomatic-sh-ryo-{table,tree,symbols,measure}` | the generator's output from the snapshot, by absolute path; never edited |
| the record | `domain/operators/trial.md` (evidence repository) | new; the one file the trial writes outside its folders |
| the logs | `$O/{test.log, test.rev, listing-diff.txt, stub-listing-diff.txt, ryo_operators.json, stub/ryo_operators.json, Cargo.lock.2a207464c, *.log}` | outside every repository; read by the acceptance |

No concept of the product is moved, routed or deleted by this bead: the copies sweep is the trial's own output (MOVE lines).

### 2.2 Structure

```
/workspaces/ryo-trial-operators/                       (worktree, branch claude/trial-operators at 2a207464c; build 139 untouched)
└── crates/ryo/crates/domain/
    └── idiomatic-sh-ryo-operators/                    + domain layer crate (nu-hex domain); its own [workspace] root (harness)
        ├── Cargo.toml                                 + the work order's manifest row, with the harness deviations of 2.3
        ├── Cargo.lock                                 + copied from the stubs' lock (build 139's), then resolved offline
        └── src/, tests/, benches/                     + exactly sheet 5t "Files" (prepare/, run/, operator_catalog/, compare/, kernels/, stops/;
                                                         file roles by primitive: interface.rs, service.rs, types.rs, value.rs, item.rs, *_test.rs)
/workspaces/idiomatic-target/ryo-trial-operators-out/  + O: the snapshot and the logs
├── contracts/                                         + snapshot of build/ports/stage2/contracts (20 MB), taken once at the start
├── Cargo.lock.2a207464c                               + build 139's lock, the generator's STUB_LOCK
├── ryo_operators.json, stub/ryo_operators.json        + rustdoc JSON of the trial crate and of the stub crate
├── listing-diff.txt, stub-listing-diff.txt            + listing-diff.py output for each
└── test.log, test.rev, check.log, nightly-*.log       + the last runs and the HEAD they ran at
/workspaces/idiomatic-target/ryo-trial-operators-stubs/  + ST: stub-workspace.py output (30 crates, its own workspace)
/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/domain/operators/
└── trial.md                                           + the record
```

### 2.3 Interfaces and contracts

The contract the trial builds to is api.txt (394 lines), unchanged; the trial adds no public item and no interface. The only shapes this scope fixes
are the harness's:

```toml
# crates/ryo/crates/domain/idiomatic-sh-ryo-operators/Cargo.toml: the harness lines (everything else is the work order's)
[workspace]                                         # its own root: crates/ryo is not edited
[dependencies]
idiomatic-sh-ryo-table   = { path = "/workspaces/idiomatic-target/ryo-trial-operators-stubs/idiomatic-sh-ryo-table" }
idiomatic-sh-ryo-tree    = { path = "/workspaces/idiomatic-target/ryo-trial-operators-stubs/idiomatic-sh-ryo-tree" }
idiomatic-sh-ryo-symbols = { path = "/workspaces/idiomatic-target/ryo-trial-operators-stubs/idiomatic-sh-ryo-symbols" }
idiomatic-sh-ryo-measure = { path = "/workspaces/idiomatic-target/ryo-trial-operators-stubs/idiomatic-sh-ryo-measure" }
# externals: only those brief item 3 allows, each `=<the version of fact 4>`
[dev-dependencies]
# the stubs by the same paths, WITHOUT features = ["fixtures"] (fact 3); recorded under Harness
```
A test whose code names an item no stub defines (table's fixture store, a dependency's `fixtures` item) cannot compile, and one such test would stop
every test from running. It is written as the work order says and its `#[test]` function (or its module line) carries `#[cfg(any())]` with the
comment `// trial: stub gap, <item>`; its tests.tsv row is STUB-GAP `compile:<item>`. Nothing else is gated. Each `#[cfg(any())]` is a throwaway harness deviation, recorded
under Harness, not a test exemption; it must not carry into the real build. The FIX for the work order's `features = ["fixtures"]` dev
dependencies belongs to the table and measure listings, not to operators.

The **record's format** (trial.md, before the first `## `):
```
# Trial: domain/operators from its work order (bead ryo-fmx3.1.13.23.4.169)
BRANCH: claude/trial-operators
HEAD: <40 hex>
SNAPSHOT: /workspaces/idiomatic-target/ryo-trial-operators-out/contracts taken=<ISO 8601>
SNAPSHOT-TREE sha256 <64 hex>                                   (over every file of the snapshot, step 0)
INPUT brief.md sha256 <64 hex>                                  (and moves.tsv, tests.tsv, api.txt, sheet.md: 5 lines)
STUBS: /workspaces/idiomatic-target/ryo-trial-operators-stubs crates=<n>
CLOCK start=<ISO 8601> end=<ISO 8601> minutes=<n>
PHASE <A|compare|operator_catalog|prepare|kernels|stops|run> start=<ISO> end=<ISO>   or   PHASE <name> not-reached      (7 lines)
CHECK exit=<n>
LISTING lines=<n> baseline=<m>
API listed=394 not-compiled=<n>
MOVES total=876 applied=<a> not-applied=<b> not-reached=<c>
TODO <todo!() occurrences under src/>
TESTS total=246 pass=<p> fail=<f> stub-gap=<s> not-reached=<n> dropped=<d>
CHOICES <n>
RESULT compile: PASS|FAIL
RESULT listing: PASS|FAIL
RESULT tests: PASS|FAIL
RESULT moves: PASS|FAIL
```
Sections, these exact headings and line forms:
- `## Choices`: `CHOICE <n>: <snapshot-relative file>:<line> | <what was left open> | picked: <what the builder did>` and `FIX <n>: <file>:<line>:
  <the exact edit: replace "<old>" with "<new>", or add after the line "<text>">`. Numbered from 1, one FIX per CHOICE.
- `## Moves`: `MOVE L<moves.tsv line> NOT-APPLIED: <reason; a CHOICE number or a stub/harness reason>` and `MOVE L<line> NOT-REACHED`.
- `## API lines that did not compile`: `API L<api.txt line>: <the error, and a CHOICE number or a stub reason>`.
- `## Tests`: `TEST L<tests.tsv line> <PASS|FAIL|STUB-GAP|NOT-REACHED|DROPPED> <built test path(s), comma-separated, or -> <evidence>`, where
  STUB-GAP evidence is `panicked:<stub file path as the log prints it>` or `compile:<item>`, and other evidence is free text.
- `## Harness`: every deviation the stubs forced (the `[workspace]` root, the path dependencies, the dropped dev features, each `#[cfg(any())]`).
- `## Clock and rate`: rows applied per hour per phase; listing lines per hour in phase A; the extrapolated time for the whole crate.

### 2.4 Logical flow and primitives

These are harness steps; none is a nu-hex primitive. The trial crate's primitives are the work order's (sheet 5t "Files"), so the
omission here is stated, not a gap.

1. **Snapshot** (step 0): copy the contracts folder; `chmod -R a-w $SNAP`; record five sha256s and one tree sha256
   (`cd $SNAP && find . -type f | sort | xargs sha256sum | sha256sum`, the line SNAPSHOT-TREE). (Cargo re-resolves the stub workspace and rewrites its `Cargo.lock` on the first `cargo check`; the stub diff excludes that lock.)
2. **Stubs**: generate from the snapshot; check the four dependency stubs and the operators stub compile; take the stub operators crate's rustdoc JSON
   and its listing-diff output (the control).
3. **Phase A, the surface**: Cargo.toml, lib.rs and every file of sheet 5t "Files"; every api.txt line written with its signature (bodies `todo!()`
   where a later phase moves the code). End: CHECK and LISTING, trial.md written.
4. **Phases by concept, in this order:** compare, operator_catalog, prepare, kernels, stops, run. In each: apply its moves.tsv rows in file order,
   replacing `todo!()`s; build its tests.tsv rows; run CHECK and the tests; update trial.md (MOVE, API, TEST, CHOICE lines, PHASE line).
5. **Stop** at the cap or when run is done: final CHECK, LISTING, test run (with `test.rev`), trial.md complete, acceptance run from `$W`.

The order is dependency order: compare and the catalog are leaf concepts whose tests can pass against stubs; prepare consumes them; run consumes all.

### 2.5 The one path

One record (trial.md), one snapshot, one stub tree, one listing route (rustdoc JSON into listing-diff.py). The builder does not keep a second copy of
the crate, a second manifest, or notes outside trial.md.

### 2.6 Isolation test and census

Not a product change: no seam is replaced and no census row moves. The trial's output **is** an isolation measure for the real build: each CHOICE
and NOT-APPLIED row is a place the real builder would stop.

### 2.7 Tests and the planted-bug table

The trial's own checks are the acceptance's. Planted errors in the record and what catches them:

| Behaviour | Planted error | What catches it |
|---|---|---|
| the inputs are the snapshot | trial.md hashes the live (moving) files | INPUT lines against the snapshot's sha256 |
| the stubs are unedited | a stub body filled in to make a test pass | stubs regenerated from the snapshot and `diff -r` over the sources (cargo rewrites the stubs' `Cargo.lock` at step 0, so the lock is excluded) |
| only the new crate changed | an edit to build 139's crates or `crates/ryo/Cargo.toml` | `git diff --name-only 2a207464c HEAD` outside the crate is empty |
| dependencies as the work order says | relations, ryoql or globset added; a stub replaced by a real crate | Cargo.toml parsed: the four stub paths, externals only from brief item 3 ([dev-dependencies] are not checked by the acceptance; trial.md lists them under Harness) |
| compile claimed | CHECK exit 0 recorded on a red crate | the check re-run in the acceptance |
| listing claimed | a hand-edited diff file | listing-diff.py re-run on the saved JSON, `cmp` with the file |
| a test claimed PASS | a test name not in the log, or a stale log | `test <path> ... ok` in `test.log`; `test.rev` equals HEAD |
| a stub gap claimed for a real failure | a crate bug labelled STUB-GAP | the panic location must be under `$ST`, or the item must not exist in the stubs |
| moves silently skipped | rows neither applied nor listed | counts sum to 876; nothing NOT-REACHED implies no `todo!()` |
| a choice resolved silently | the builder edits the sheet | snapshot hashes; the live sheets are not the builder's (2.8); reviewers read CHOICE lines |
| a FIX that points nowhere | a FIX naming a missing file or line | each CHOICE/FIX line names an existing line of the snapshot |
| not observable mechanically | a choice the builder made without noticing it was open | the reviewer of trial.md; the real build's review rounds |

### 2.8 Enforcement and boundaries

**The builder may touch:** the crate folder in `$W` (commits on `claude/trial-operators`); `$O` and `$ST`, which it creates; and `trial.md`.
**It may not:** edit any file under `build/ports/stage2/contracts` other than `trial.md` (a fix is written as a FIX line, never applied); edit a stub
(a gap is recorded); edit build 139's tree, `crates/ryo/Cargo.toml` or its lock; read the operators folder's `review.md` or `adversarial-review.md`,
other crates' briefs, or any earlier trial or PM note, unless the work order cites it (the trial measures the work order, not the folklore); ask the
PM to resolve a choice (it picks, records, and goes on); use subagents; push, open a PR, or delete anything (the PM removes `$W`, `$O`, `$ST` and the
branch by exact path); run cargo outside the forms of fact 5.

| Boundary | What holds it |
|---|---|
| only the crate folder changes in the worktree | the acceptance (`git diff --name-only`, clean tree) |
| dependencies are the stubs, unedited | Cargo (path dependencies); the acceptance (regenerate and diff; manifest parse) |
| the work order is not edited by the trial | the snapshot (the trial never reads the live files after step 0); the boundary above; reviewers (the live files change under another session, so their hashes cannot hold it) |
| cargo forms | the shell guard |
| the record is honest | the acceptance (section 3) |

No Tastemaker asset is needed: nothing lands, and the work order's own Tastemaker entries (brief item 6) are not run against stubs (2.9).

### 2.9 Smallest version, and what does not apply

The smallest useful trial is phase A plus the first concept: the listing alone shows whether 394 lines can be written as given. The recommended cap
reaches further (decision 1). Not run in the trial, because they need real dependencies, the integrator, or images: `tm check` (brief item 6), the
allocation test's numbers, `cargo bench`, `cargo tree` (the manifest parse stands in), the gate lines of brief item 7 (images, price-line, window-nine)
and brief item 9's profile commands. Each is listed under Harness as not run, with its reason.

---

## 3. The build plan

**Fixed values:**
```
K=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts      W=/workspaces/ryo-trial-operators
CR=crates/ryo/crates/domain/idiomatic-sh-ryo-operators                 O=/workspaces/idiomatic-target/ryo-trial-operators-out
ST=/workspaces/idiomatic-target/ryo-trial-operators-stubs              SNAP=$O/contracts      N=nightly-2026-08-01
CHECK target: /workspaces/idiomatic-check-target/ryo-trial-operators   (stubs: ..-stubs; nightly: ..-nightly, ..-stubs-nightly)
TEST target:  /workspaces/idiomatic-target/ryo-trial-operators
```
**Commands** (all from `$W` unless a `cd` is shown):
- **SNAP**: `mkdir -p $O && cp -a $K $SNAP && rm -rf $SNAP/checks/__pycache__ && git -C $W show 2a207464c:crates/ryo/Cargo.lock > $O/Cargo.lock.2a207464c`
- **STUBS**: `STUB_LOCK=$O/Cargo.lock.2a207464c python3 -I $SNAP/checks/stub-workspace.py $SNAP $ST`, then
  `cd $ST && RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-table -p idiomatic-sh-ryo-tree -p idiomatic-sh-ryo-symbols -p idiomatic-sh-ryo-measure -p idiomatic-sh-ryo-operators --offline --target-dir /workspaces/idiomatic-check-target/ryo-trial-operators-stubs`
- **CHECK**: `RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-operators --manifest-path $CR/Cargo.toml --all-targets --features fixtures --offline --target-dir /workspaces/idiomatic-check-target/ryo-trial-operators > $O/check.log 2>&1`
- **JSON** (for a crate folder `D` and output folder `J`; `D=$W/$CR, J=$O` for the trial, `D=$ST/idiomatic-sh-ryo-operators, J=$O/stub` for the control,
  with the matching nightly target `NT`):
  `touch $D/src/lib.rs && cargo +$N check -v -p idiomatic-sh-ryo-operators --manifest-path $D/Cargo.toml --offline --target-dir $NT > $J/nightly-check.log 2>&1`,
  then `rustdoc +$N -Z unstable-options --output-format json --edition 2024 --crate-type lib --crate-name ryo_operators -L dependency=$NT/debug/deps $(grep -- '--crate-name ryo_operators ' $J/nightly-check.log | grep -o -- '--extern [^ ]*' | tr '\n' ' ') -o $J $D/src/lib.rs`
- **LISTING**: `python3 -I $SNAP/checks/listing-diff.py ryo_operators $O/ryo_operators.json $SNAP > $O/listing-diff.txt; python3 -I $SNAP/checks/listing-diff.py ryo_operators $O/stub/ryo_operators.json $SNAP > $O/stub-listing-diff.txt`
- **TEST**: `flock /workspaces/.cargo-build.lock cargo test -p idiomatic-sh-ryo-operators --manifest-path $CR/Cargo.toml --features fixtures --offline --no-fail-fast --target-dir /workspaces/idiomatic-target/ryo-trial-operators > $O/test.log 2>&1; git rev-parse HEAD > $O/test.rev`
  (run after the commit it reports on, so `test.rev` is HEAD)

**Order, proofs and times:**
0. `date -u +%FT%TZ` is CLOCK start. SNAP; `chmod -R a-w $SNAP`; record the five INPUT hashes from `$SNAP/domain/operators` and the
   SNAPSHOT-TREE hash. STUBS (cargo rewrites $ST/Cargo.lock; the acceptance diff excludes it); proof: the generator prints
   "30 crates" and the stub check exits 0 (if it does not, stop: the stubs no longer compile together and the PM decides). JSON and LISTING for the
   control; record `baseline=` (expected 0 lines; if not 0, the tool and this nightly disagree, and RESULT listing compares the two diffs' lines,
   2.3). About 20 minutes.
1. **Phase A** (commit "trial(operators): phase A, the surface"). Proof: CHECK; JSON; LISTING. trial.md written with every count so far
   (moves and tests not yet attempted are NOT-REACHED). About 2-3 hours (estimate).
2. **Phases compare, operator_catalog, prepare, kernels, stops, run**, one commit each ("trial(operators): <phase>"). Proof per phase: CHECK, TEST,
   trial.md updated. Stop when the cap is reached, at whatever row; the next row onward is NOT-REACHED.
3. **Close**: final CHECK, JSON, LISTING, TEST at the last commit; CLOCK end; trial.md complete; the acceptance below run from `$W`; report
   `df -h /workspaces`.

**Proofs only the integrator can run:** `cargo public-api -p idiomatic-sh-ryo-operators -sss` as a cross-check of the JSON route (brief item 7's own form),
from an integration tree; not needed for the trial's RESULTs.

**Expected against actual** (guesses):

| # | What | Expected |
|---|---|---|
| E1 | the stub control's listing-diff | 0 lines (stub-compile.md: the self-check gave 0 for every crate on 28 Nov) |
| E2 | phase A reaches CHECK exit 0 | yes, with a handful of API lines needing a CHOICE (types another listing names but this one does not import; `Swapped` and `KernelRun` generics) |
| E3 | CHOICES | 20-60, most in moves.tsv `rewritten` rows (401) whose note says what to keep but not how to fit the new contract |
| E4 | tests passing against stubs | compare and operator_catalog item tests (about 70 rows carried or restated) pass; run, prepare and kernels tests are mostly STUB-GAP (the table and symbols stubs `todo!()`) |
| E5 | rate | about 60-120 moves rows per hour on restored-main rows, 10-30 on rewritten rows; the whole crate extrapolates to 20-40 hours |

**Criteria (by number).** 7, 8: every claim in the record is recomputed. 9: the guard and Cargo first, then the acceptance. 10: an approved throwaway.
12-16: not run against stubs (2.9). 17: the clock and rate are recorded per phase. 18: the existing generator and listing tool, no new script. 21:
one record format for every row kind. The others concern product code, which this bead does not land.

ACCEPTANCE:
set -euo pipefail
TR=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/domain/operators/trial.md
CR=crates/ryo/crates/domain/idiomatic-sh-ryo-operators
ST=/workspaces/idiomatic-target/ryo-trial-operators-stubs
O=/workspaces/idiomatic-target/ryo-trial-operators-out
SNAP=$O/contracts
BASE=2a207464cebad3f30235abc5c9276de4bc6a1e9e
test -f "$TR"
test "$(git rev-parse --abbrev-ref HEAD)" = claude/trial-operators
test -z "$(git branch -r --contains HEAD)"
test -z "$(git config --get branch.claude/trial-operators.remote || true)"
test "$(git merge-base HEAD "$BASE")" = "$BASE"
test -z "$(git status --porcelain)"
# the builder touched only the new crate
test -z "$(git diff --name-only "$BASE" HEAD -- . ":!$CR")"
test "$(sed -n 's/^HEAD: \([0-9a-f]\{40\}\)$/\1/p' "$TR")" = "$(git rev-parse HEAD)"
test "$(cat "$O/test.rev")" = "$(git rev-parse HEAD)"
# the stubs are the generator's output from the snapshot, unedited
TMP=$(mktemp -d)
STUB_LOCK="$O/Cargo.lock.2a207464c" python3 -I "$SNAP/checks/stub-workspace.py" "$SNAP" "$TMP/stubs" > /dev/null
test -z "$(diff -r -x target -x Cargo.lock "$TMP/stubs" "$ST" || true)"
# the compile, re-run in the check form the guard allows
if RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-operators --manifest-path "$CR/Cargo.toml" --all-targets --features fixtures --offline --target-dir /workspaces/idiomatic-check-target/ryo-trial-operators > "$TMP/check.log" 2>&1; then RC=0; else RC=$?; fi
# the listing, re-derived from the saved rustdoc JSON (trial crate, and the stub crate's own as the control)
python3 -I "$SNAP/checks/listing-diff.py" ryo_operators "$O/ryo_operators.json" "$SNAP" > "$TMP/listing.txt" || true
python3 -I "$SNAP/checks/listing-diff.py" ryo_operators "$O/stub/ryo_operators.json" "$SNAP" > "$TMP/baseline.txt" || true
cmp -s "$TMP/listing.txt" "$O/listing-diff.txt"
cmp -s "$TMP/baseline.txt" "$O/stub-listing-diff.txt"
TODO=$(grep -rho 'todo!(' "$CR/src" | wc -l)
python3 - "$TR" "$CR" "$ST" "$O" "$SNAP" "$RC" "$TODO" <<'PY'
import datetime, hashlib, re, sys, tomllib
from pathlib import Path
TR, CR, ST, O, SNAP = (Path(a) for a in sys.argv[1:6])
RC, TODO = int(sys.argv[6]), int(sys.argv[7])
OPS = SNAP / "domain/operators"
t = TR.read_text()
top = t.split("\n## ", 1)[0]
def one(pat):
    m = re.findall(pat, top, re.M)
    assert len(m) == 1, ("expected exactly one line before the first heading", pat, len(m))
    return m[0]
def section(name):
    assert f"\n## {name}\n" in t, ("missing section", name)
    return t.split(f"\n## {name}\n", 1)[1].split("\n## ", 1)[0]
for h in ("Choices", "Moves", "API lines that did not compile", "Tests", "Harness", "Clock and rate"):
    section(h)
one(r'^BRANCH: (claude/trial-operators)$')
one(rf'^SNAPSHOT: {O}/contracts taken=(\S+)$')
files = sorted((q for q in SNAP.rglob('*') if q.is_file()), key=lambda q: './' + q.relative_to(SNAP).as_posix())
tree = hashlib.sha256(''.join(f"{hashlib.sha256(q.read_bytes()).hexdigest()}  ./{q.relative_to(SNAP).as_posix()}\n" for q in files).encode()).hexdigest()
assert one(r'^SNAPSHOT-TREE sha256 ([0-9a-f]{64})$') == tree, 'the snapshot changed after step 0'
for f in ("brief.md", "moves.tsv", "tests.tsv", "api.txt", "sheet.md"):
    assert one(rf'^INPUT {re.escape(f)} sha256 ([0-9a-f]{{64}})$') == hashlib.sha256((OPS / f).read_bytes()).hexdigest(), (f, "the snapshot is not the input recorded")
# Cargo.toml: the four stubs and the listed externals only
man = tomllib.loads((CR / "Cargo.toml").read_text())
deps = man.get("dependencies", {})
stubs = {"idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-measure"}
allowed = stubs | {"regex", "regex-automata", "heck", "hashbrown", "rustc-hash", "num-bigint", "unicode-width", "thiserror"}
assert stubs <= set(deps) <= allowed, ("dependencies", sorted(deps))
for s in stubs:
    assert deps[s]["path"] == f"{ST}/{s}", (s, "not the trial's stub")
assert "workspace" in man, "the trial crate is its own workspace root"
# clock
st, en, mins = one(r'^CLOCK start=(\S+) end=(\S+) minutes=(\d+)$')
span = (datetime.datetime.fromisoformat(en) - datetime.datetime.fromisoformat(st)).total_seconds() / 60
assert abs(span - int(mins)) <= 1, ("CLOCK minutes", span, mins)
for ph in ("A", "compare", "operator_catalog", "prepare", "kernels", "stops", "run"):
    one(rf'^PHASE {ph} (start=\S+ end=\S+|not-reached)$')
# compile
assert int(one(r'^CHECK exit=(\d+)$')) == RC, ("CHECK exit differs from the re-run", RC)
# listing
lines = (O / "listing-diff.txt").read_text().splitlines()
base = (O / "stub-listing-diff.txt").read_text().splitlines()
n, m = one(r'^LISTING lines=(\d+) baseline=(\d+)$')
assert (int(n), int(m)) == (len(lines), len(base)), "LISTING counts"
# api lines
api = (OPS / "api.txt").read_text().splitlines()
cut = next(i for i, l in enumerate(api, 1) if l.startswith("# NO LONGER PUBLIC"))
public = {i for i, l in enumerate(api, 1) if i < cut and l.strip() and not l.startswith("#")}
assert len(public) == 394, ("api.txt public lines", len(public))
api_rows = re.findall(r'^API L(\d+): \S.*$', section("API lines that did not compile"), re.M)
assert len(set(api_rows)) == len(api_rows) and {int(x) for x in api_rows} <= public, "API rows must name distinct public api.txt lines"
assert one(r'^API listed=394 not-compiled=(\d+)$') == str(len(api_rows)), "API count"
# moves
mv = (OPS / "moves.tsv").read_text().splitlines()
mrows = {i for i, l in enumerate(mv, 1) if l and not l.startswith("#") and not l.startswith("source_rev\t")}
assert len(mrows) == 876, ("moves rows", len(mrows))
mlines = re.findall(r'^MOVE L(\d+) (NOT-APPLIED: \S.*|NOT-REACHED)$', section("Moves"), re.M)
nums = [int(x) for x, _ in mlines]
assert len(set(nums)) == len(nums) and set(nums) <= mrows, "MOVE rows must name distinct moves.tsv data lines"
na = sum(1 for _, s in mlines if s.startswith("NOT-APPLIED"))
nr = sum(1 for _, s in mlines if s == "NOT-REACHED")
a, b, c = one(r'^MOVES total=876 applied=(\d+) not-applied=(\d+) not-reached=(\d+)$')
assert (int(a), int(b), int(c)) == (876 - na - nr, na, nr), "MOVES counts"
assert one(r'^TODO (\d+)$') == str(TODO), "TODO count"
assert nr > 0 or TODO == 0, ("every move applied, yet todo!() remains", TODO)
# tests
tt = (OPS / "tests.tsv").read_text().splitlines()
trows = {i: l.split("\t") for i, l in enumerate(tt, 1) if l and not l.startswith("#") and not l.startswith("source_rev\t")}
assert len(trows) == 246, ("tests rows", len(trows))
log = (O / "test.log").read_text(errors="replace")
stubsrc = "\n".join(p.read_text() for p in ST.rglob("*.rs") if "/target/" not in str(p))
tl = re.findall(r'^TEST L(\d+) (PASS|FAIL|STUB-GAP|NOT-REACHED|DROPPED) (\S+) (\S.*)$', section("Tests"), re.M)
assert sorted(int(x[0]) for x in tl) == sorted(trows), "one TEST line per tests.tsv row"
tally = dict.fromkeys(("PASS", "FAIL", "STUB-GAP", "NOT-REACHED", "DROPPED"), 0)
for ln, status, paths, ev in tl:
    tally[status] += 1
    row = trows[int(ln)]
    assert (status == "DROPPED") == (row[4] == "dropped"), (ln, "DROPPED iff the row is dropped")
    names = [] if paths == "-" else paths.split(",")
    if status == "PASS":
        assert names and all(f"test {p} ... ok" in log for p in names), (ln, "PASS without an ok line")
    elif status == "FAIL":
        assert names and any(f"test {p} ... FAILED" in log for p in names), (ln, "FAIL without a FAILED line")
    elif status == "STUB-GAP":
        m1 = re.fullmatch(r'panicked:(\S+)', ev)
        m2 = re.fullmatch(r'compile:(\w+)', ev)
        assert m1 or m2, (ln, "STUB-GAP evidence")
        if m1:
            assert m1[1].startswith(str(ST) + "/") and f"panicked at {m1[1]}" in log, (ln, "not a panic in a stub")
        else:
            assert not re.search(rf'\b{m2[1]}\b', stubsrc), (ln, "the item exists in the stubs")
p, f, s, nrt, d = one(r'^TESTS total=246 pass=(\d+) fail=(\d+) stub-gap=(\d+) not-reached=(\d+) dropped=(\d+)$')
assert (int(p), int(f), int(s), int(nrt), int(d)) == tuple(tally[k] for k in ("PASS", "FAIL", "STUB-GAP", "NOT-REACHED", "DROPPED")), "TESTS counts"
# choices: each with its fix, naming a line of a snapshot file
ch = section("Choices")
cs = re.findall(r'^CHOICE (\d+): (\S+?):(\d+) \| \S.* \| picked: \S.*$', ch, re.M)
fx = re.findall(r'^FIX (\d+): (\S+?):(\d+): \S.*$', ch, re.M)
assert [x[0] for x in cs] == [str(i) for i in range(1, len(cs) + 1)] and sorted(x[0] for x in fx) == sorted(x[0] for x in cs), "CHOICE/FIX numbering"
for _, path, line in cs + fx:
    q = SNAP / path
    assert q.is_file() and 1 <= int(line) <= len(q.read_text().splitlines()), (path, line, "not a line of the snapshot")
assert one(r'^CHOICES (\d+)$') == str(len(cs)), "CHOICES count"
# results follow from the record
res = {"compile": RC == 0, "listing": set(lines) == set(base), "tests": tally["FAIL"] == 0 and tally["NOT-REACHED"] == 0, "moves": nr == 0}
for k, v in res.items():
    assert one(rf'^RESULT {k}: (PASS|FAIL)$') == ("PASS" if v else "FAIL"), (k, "RESULT does not follow")
print("ACCEPTED", " ".join(f"{k} {'PASS' if v else 'FAIL'}" for k, v in res.items()), f"choices {len(cs)}")
PY
END ACCEPTANCE

Notes on the acceptance:
- It has no `!` lines; negative checks use `test -z "$(.. || true)"`. It runs one `cargo check` (the guard's check form, fact 5), two listing-diff runs
  and one stub generation (1.7 s).
- It does not re-run the tests (they need the build lock and minutes); it holds the log to HEAD through `test.rev`.

---

## Decisions for the PM

1. **The cap.** DECIDED (PM, 29 Nov): (a). (a) 8 hours of builder clock, phases in the order of 2.4, trial.md current at every phase end (**recommended**: phase A and the leaf
   concepts carry most of the open choices, and the rate measured by then extrapolates the rest); (b) no cap, the whole crate (about 20-40 hours,
   estimate E5), which is the real build run once on stubs; (c) phase A only (about 3 hours), the listing alone. **Recommend (a)**; extend phase by
   phase if the first phases show the later ones will be different in kind.
2. **Relations.** DECIDED (PM, 29 Nov): follow the work order. The launch lists relations as a dependency; the work order forbids it. **Recommend: follow the work order**; if the builder finds
   a line that needs relations, that is a CHOICE with its FIX.
3. **What the builder may read.** DECIDED (PM, 29 Nov): the work order and what it cites. **Recommend: the work order and what it cites, nothing else** (2.8): the operators folder's `review.md` and
   `adversarial-review.md` hold reasoning that a real builder would not be handed, and reading them would hide gaps.
4. **Who applies the fixes.** DECIDED (PM, 29 Nov): FIX lines listed, not applied. The trial applies none. **Recommend: the PM hands trial.md's FIX lines to the session drafting the sheets** (it owns
   those files now), and the real operators build starts from the fixed work order.

## Risks

- **Scale against the cap.** Most moves rows may end NOT-REACHED; the record still holds, and decision 1 says how to read it.
- **The work order moves under the trial.** Held by the snapshot; the FIX lines name snapshot lines, so the session applying them must map them onto
  the current files (the line text is in each FIX).
- **The listing route.** The nightly JSON may not match listing-diff.py's parser; the stub control shows it at step 0, and RESULT listing compares
  against the control.
- **Path dependencies across workspaces.** The trial crate's own `[workspace]` with absolute path dependencies into another workspace's members
  resolves: checked at the resolution level by the round-2 scope review (offline metadata rc 0, S9). Compile is unverified until phase
  A's first CHECK.
- **Stub gaps hide real failures.** A test that panics in a stub never reaches the operators code after it; STUB-GAP rows are not evidence that the
  code is right, and trial.md must not say they are.
- **The builder's judgement of "open".** The acceptance proves the record is consistent, not complete; the reviewer reads the CHOICE lines against
  the rewritten rows.

## Not checked

- That `cargo test --manifest-path` from `$W` passes the guard once the crate exists (fact 5's refusal today is "no package this branch changes";
  inference that it passes then).
- That `rustdoc` accepts the `--extern` arguments copied from `cargo check -v` unquoted (cargo prints them unquoted when paths hold no spaces).
- Phase times and the rate (E2-E5 are guesses).

## Scope review

Round 1 (ROUND=1). Graded every row (RESHAPE). PM decisions of 29 Nov taken as given: an 8-hour cap with the report's phase order; the builder reads only the work order and what it cites; FIX lines listed, not applied.

- S1 PASS: The gain is named against the owner's 28 Nov ('sheet validates, work order instructs') and 29 Nov ('be bulletproof up front') rules. No work order has yet been built from, and this one is the largest and the most rewritten (876 moves rows, 394 listing lines, 246 tests; all recounted now). The detour is bounded by the cap, which the PM decided on 29 Nov: 8 hours with the report's phase order. Overlap is resolved: the trial does not edit the sheets, it works from a snapshot, and FIX lines are listed, not applied (PM, 29 Nov). C3 shares only the machine.
- S2 PASS: The Structure tree, the Interfaces block (harness Cargo.toml and record format) and the Logical flow are present. Each concept has a home: the crate at crates/ryo/crates/domain/idiomatic-sh-ryo-operators as its own [workspace] root, the stubs in $ST, the snapshot and logs in $O, and the record in trial.md. The scope rightly adds no operators design, because the work order is what is measured. The relations decision matches sheet.md:916 (IMPORTS: table, tree, symbols, measure) and brief.md:121 (DO NOT ... import relations), both checked. The Logical flow names no nu-hex primitive per step (they are harness steps); see note 1.
- S3 PASS: The public surface is api.txt's 394 lines, unchanged; the trial adds no item. The harness's only shapes are written out: the [workspace] root, four absolute stub path deps, externals pinned to fact 4's versions (checked against build 139's lock: heck 0.5.0, num-bigint 0.4.8, unicode-width 0.2.2, regex 1.13.1, regex-automata 0.4.18, hashbrown 0.17.1, rustc-hash 2.1.3, thiserror 2.0.20, divan 0.1.21), and dev deps without the fixtures feature (fact 3). tm check is argued n/a against stubs (2.9).
- S4 PASS: There is one record, one snapshot, one stub tree and one listing route (rustdoc JSON into listing-diff.py). No second crate copy, manifest or notes are kept. Nothing in the product moves or is deleted.
- S5 PASS: Not a product change. No seam is replaced and no census row moves, and the scope argues this. The trial's CHOICE and NOT-APPLIED rows are themselves the isolation measure for the real build.
- S6 PASS: The BDD block gives a scenario for every outcome of the trial, each mapped to an acceptance check, with no new runner. The planted-error table covers live versus snapshot hashes, edited stubs, edits outside the crate, extra dependencies, a false CHECK exit, a hand-edited listing diff, a stale or false PASS, STUB-GAP masking a real failure, silently skipped moves, unrecorded choices and dangling FIXes. Unnoticed choices are argued as the reviewer's. The stub-regeneration check behind the second scenario cannot pass as written; that is graded under S9.
- S7 PASS: Cheapest first: Cargo path deps, the shell guard (fact 5), the snapshot, then the acceptance. The one reviewer-only boundary (the live work order is not edited, because its hashes move under another session) carries its reason. No Tastemaker asset is needed.
- S8 PASS: Criteria 7-10, 12-18 and 21 are met or argued by number; the rest concern product code that this bead does not land.
- S9 FAIL: The acceptance is red on an honest run. Step 0 runs `cargo check` in $ST, which holds build 139's Cargo.lock as copied by stub-workspace.py:948. Cargo re-resolves the stub workspace and rewrites $ST/Cargo.lock, even with --offline. Reproduced in a scratch folder: the generator's lock had sha256 3c4f2947.. (build 139's), and after `cargo metadata --offline` it was d9d55b43... The JSON step's nightly `cargo check` in $ST/idiomatic-sh-ryo-operators does the same. The acceptance then regenerates into $TMP/stubs, whose Cargo.lock is still build 139's, and runs `test -z "$(diff -r -x target "$TMP/stubs" "$ST" || true)"`, which can never be empty. Fix, at acceptance line 349: change it to `diff -r -x target -x Cargo.lock "$TMP/stubs" "$ST"`. Also say in fact 2 / step 0 that cargo rewrites the stubs' lock, and keep the 2.7 'stubs are unedited' row as a check of the sources only. Everything else checks out: the guard forms (guard_shell.py builder_check :404-442, and branch_packages finds the new crate by path), listing-diff.py's arguments (LIBRARY BUILT [CONTRACTS_DIR]) and the record regexes.
- S10 PASS: Three citations spot-checked, and all hold: sheet.md:916 ('IMPORTS: table, tree, symbols, measure'); api.txt:516 is `# NO LONGER PUBLIC` with 394 non-comment lines before it; tests.tsv has 246 rows (55 carried, 165 restated, 25 new, 1 dropped) and moves.tsv 876. Also checked: fact 4's versions in build 139's lock, and the generator's output ('30 crates, 1069 definitions, 407 impls', re-run in a scratch folder). Guesses are marked (E1-E5, the 2-3 builder-days).

Notes for the builder (fix in the first commit):
1. 2.4 Logical flow: say that the steps are harness steps with no nu-hex primitive, and that the trial crate's primitives are the work order's (sheet 5t 'Files'), so the omission is stated and not a gap.
2. The INPUT hashes prove that trial.md matches the snapshot at the end. They prove neither that the snapshot was the live files when copied nor that it stayed unedited, because the builder may write $O. In step 0, after SNAP, run `chmod -R a-w $SNAP`, and record one sha256 over the snapshot tree (for example `find $SNAP -type f | sort | xargs sha256sum | sha256sum`). The acceptance can then recompute it.
3. `#[cfg(any())]` on stub-gap tests is a harness deviation on a throwaway, recorded under Harness, and is not a test exemption. trial.md should say it must not carry into the real build. The FIX for the work order's `features = ["fixtures"]` dev deps (fact 3) belongs to the table/measure listings, not to operators.
4. The acceptance does not check [dev-dependencies]. Either assert they are only the four stubs plus divan, or say in 2.7 that they are unchecked.
5. PM decision 3 (read only the work order and what it cites) is now decided: mark it so in 'Decisions for the PM', and the same for decisions 1 (8-hour cap, phase order of 2.4), 2 and 4 (FIX lines listed, not applied).

VERDICT: FAIL

## Scope review (round 2)

Round 2 (ROUND=2). Re-graded every row against the report as it is now. Changed since round 1: 2.4 step 1, the 2.7 'stubs are unedited' row, and acceptance line 349 (`diff -r -x target -x Cargo.lock "$TMP/stubs" "$ST"`).

- S1 PASS: Unchanged since round 1. The gain is named against the owner's 28 Nov ('sheet validates, work order instructs') and 29 Nov ('bulletproof up front') rules; the detour is bounded by the 8-hour cap and the phase order; the snapshot resolves the overlap with the session drafting the sheets, and the FIX lines are listed, not applied. C3 shares only the machine.
- S2 PASS: Unchanged. The Structure tree, the Interfaces block (the harness Cargo.toml and the record format) and the Logical flow are all present. Each concept has a home ($W crate as its own [workspace] root, $ST, $O, trial.md). The harness steps carry no nu-hex primitive (note 1).
- S3 PASS: Unchanged. The surface is api.txt's 394 lines and the trial adds nothing. The harness manifest is written out, with externals pinned to build 139's lock versions. tm check is argued n/a against stubs (2.9).
- S4 PASS: Unchanged. There is one record, one snapshot, one stub tree and one listing route; no second copy is kept.
- S5 PASS: Unchanged. Not a product change: no seam is replaced and no census row moves. The CHOICE and NOT-APPLIED rows are the isolation measure.
- S6 PASS: The second scenario ('regenerating the stubs gives the same tree') is now provable. Its check compares the sources and excludes only the lock that cargo rewrites, and the 2.7 row says so. The planted-error table is otherwise as in round 1 and covers every row kind.
- S7 PASS: Unchanged. The order is Cargo path deps, then the shell guard, then the snapshot, then the acceptance. The one reviewer-held boundary carries its reason, and no Tastemaker asset is needed.
- S8 PASS: Unchanged. Criteria 7-10, 12-18 and 21 are met or argued by number.
- S9 PASS: The round-1 red is fixed. Reproduced now in a scratch folder: two generator runs with build 139's lock as STUB_LOCK, then `cargo metadata --offline` in one. Plain `diff -r -x target` differs on Cargo.lock only, and `diff -r -x target -x Cargo.lock` is empty (rc 0). `-x` matches by basename, so every nested lock is excluded too. Nothing else writes into $ST: the target dirs are external, `touch` changes only the mtime, and rustdoc writes to $O/stub. Also checked: a standalone `[workspace]` crate with absolute path deps on the four stubs plus `regex = "=1.13.1"` resolves offline (`cargo metadata` rc 0), so the cross-workspace risk is retired at the resolution level. The guard forms, listing-diff.py's arguments and the record regexes stand as in round 1.
- S10 PASS: Three citations re-checked against the live files now, and all hold. sheet.md:916 is 'IMPORTS: table, tree, symbols, measure'. api.txt:516 is `# NO LONGER PUBLIC`, with 394 non-comment lines before it. brief.md:119-121 (item 8 'DO NOT: ... import relations, ryoql, plan,') holds; the citation is 'brief item 8'. Recounted: moves.tsv has 876 data rows and tests.tsv 246. stub-workspace.py:948 copies STUB_LOCK in, as fact 2 says. The generator still prints '30 crates, 1069 definitions, 407 impls'.

Notes for the builder (fix in the first commit; round-1 notes 1-5 still apply and are not yet applied):
1. (round 1, note 1) 2.4: state that the steps are harness steps with no nu-hex primitive, and that the trial crate's primitives are sheet 5t 'Files'.
2. (round 1, note 2) After SNAP, run `chmod -R a-w $SNAP` and record one tree sha256 (`find $SNAP -type f | sort | xargs sha256sum | sha256sum`) that the acceptance recomputes.
3. (round 1, note 3) In trial.md, mark `#[cfg(any())]` as a throwaway harness deviation that must not carry into the real build. The fixtures-feature FIX belongs to the table/measure listings.
4. (round 1, note 4) Either assert that [dev-dependencies] are only the four stubs plus divan, or say in 2.7 that they are unchecked.
5. (round 1, note 5) Mark PM decisions 1-4 as decided (29 Nov) in 'Decisions for the PM'.
6. The PM's substitution also rewrote the round-1 review record: the round-1 S9 line now quotes the fixed command and says that it 'can never be empty'. Restore the original quote, `diff -r -x target "$TMP/stubs" "$ST"`.
7. Fact 2 and section 3 step 0 do not mention the lock rewrite; only 2.4 step 1 and 2.7 do. Add one clause to step 0 ('cargo rewrites $ST/Cargo.lock; the acceptance diff excludes it').
8. Risks, 'Path dependencies across workspaces': the risk is now checked at the resolution level (cargo metadata, see S9). Compile is still unverified until phase A's first CHECK.

VERDICT: PASS
