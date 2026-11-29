# RECHECK 29 Nov: domain/programs

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Bead ryo-fmx3.1.13.23.4.166.8 (locked spec profiling-beads/8-programs.md); epic ryo-fmx3.1.13.23.4. Judged fresh against
REVIEW-CHECKLIST.md A-N. Paths are relative to `domain/programs/` unless named. Line numbers are after the fixes below.

Scripts run from the contracts folder, 29 Nov: check-plain, check-types, check-di, check-files, check-graph, check-workorders,
check-quotes, check-ledger, leaks, dataflow, coverage, `profiling.py static domain/programs`: nothing printed for the crate
(before and after the fixes). Stub workspace (`stub-workspace.py` into a scratch dir, then `RUSTFLAGS='-D warnings' cargo check`
of all 31 packages including `idiomatic-sh-ryo-probe`, `--all-targets --offline`): 0 errors, 0 warnings.

Lines whose script reads a built crate or a run (`profiling.py outputs`, `gate-compare.py`, `price-root-split.py`, G5 `nm`,
`listing-diff.py`) cannot run before the crate exists. They are judged on the pages: PASS when the work order carries the
command with its bar and nothing on the pages stops the measure from being produced; the output check runs at build.
Marked "pages" below.

| # | Result | Decided by |
|---|---|---|
| A1 | PASS | api.txt:43 USE CASES, :145 PORTS, :148 FACTORIES, :176 NO LONGER PUBLIC; stub parse clean |
| A2 | PASS | api.txt:44-45 `Load` (dir load/), :78-79 `Bind` (dir bind/); rest reachable from their signatures |
| A3 | PASS | api.txt:145-146 no port |
| A4 | PASS | stub compile 0/0 (no port to implement) |
| A5 | PASS | api.txt:176-261 each line with its reason |
| A6 | PASS | api.txt:150, 154 one `new` per service; composed only by edges (dataflow.dot:1270-1340 `builds` from edges only) |
| A7 | PASS | brief.md:77 listing-diff DONE WHEN |
| B1 | PASS | check-plain.py: nothing |
| B2 | PASS | check-plain.py: nothing |
| B3 | PASS | check-types.py: nothing |
| B4 | PASS | stub compile 0/0 |
| B5 | PASS | sheet.md:676-678 (no Rc, Vec of rows, column store in a signature) |
| C1 | PASS (fixed) | api.txt:150, 154; brief.md:39 now names Instruments, not Profile |
| C2 | PASS | check-di.py: nothing |
| C3 | PASS | api.txt:79 `bind(&self, &Programs, BindRequest, &mut impl Intern)`: the lend within one call (PATTERN.md section 7, pick 1) |
| C4 | PASS | api.txt:157-162, 173-174 `LoadEnv`, `BindEnv` (form B: other crates' services) |
| C5 | PASS (fixed) | no `dyn` on the listing; brief.md:88 DO NOT now names the kit, not Profile |
| C6 | PASS | sheet.md 5t: no fixtures; compositions only on the edges (dataflow.dot `builds`) |
| C7 | PASS | tests.tsv:30 (fixture Parse), :40 `load_enters_its_points` (fixture Parse, Lower, RecordingKit), :41 (fixture Lower) |
| D1 | PASS | tm-entries.md:82 `domain-programs` = `idiomatic.arch/domain` |
| D2 | PASS | check-files.py: nothing |
| D3 | PASS | sheet.md 5t tree (load/, bind/: interface.rs + service.rs; no I/O, summary.md:116 tm `io-at-boundary`) |
| D4 | PASS | sheet.md 5t: no catch-all names; files small by concept |
| D5 | PASS | check-graph.py: nothing; sheet.md:670 = brief.md:48 + measure |
| E1 | PASS | tm-violations.md V6, V20, V45, V81 all FIXED; section 3 "missing" is the trunk, answered by tm-entries.md:81-82 |
| E2 | PASS | tm-entries.md:81-82 `crate-programs`, `domain-programs` at crates/domain/idiomatic-sh-ryo-programs |
| E3 | PASS | tm-entries.md:240 `entry-traits-witnessed` (line 71) re-pointed to lint; no other old-path rule names programs |
| E4 | PASS | brief.md:73-75 names `static-domain-interfaces`, `env-beside-struct`, `no-cell-copies` (tm-entries.md 5c, 5d, 6a); `test-only-features` covers measure/fixtures (tm-entries.md:389) |
| F1 | PASS | sheet.md section 7 rows 1, 8, 25, 32, 41, 49 each name a listing item; 13 parked, 46/48 lost |
| F2 | PASS | crate holds no cell (brief.md:56-57); `BoundPrograms` reads are borrowed (api.txt:86-90) |
| F3 | PASS | no hot data: brief.md:56-57 says why no allocation or crossing test |
| F4 | PASS | brief.md:62-67: gate cells, bar-cell rule with nf139, G1 +0.2%, "none of its own" (= gate-outcome.md:441-449) |
| G1 | PASS | sheet.md section 8 (start-up, ten-worker wall, Tastemaker capture through the SDK) |
| G2 | PASS | sheet.md section 8 `clocks.prepare` at batch.rs:223 and check_session.rs:914/991, both kept |
| H1 | PASS | sheet.md:28 one thing |
| H2 | PASS | sheet.md section 7 H2 paragraph: rows 1, 8 (L4), L2, L3 in load/service.rs (levers.md:47-49 ONE-CRATE); L7 (CROSSES-CONTRACT) is parked, not carried (brief.md:60) |
| I1 | PASS (fixed) | check-workorders.py: nothing; brief.md:111-113 no longer calls 8.10 "open with the owner" |
| I2 | PASS (fixed) | coverage.py: no failure; brief.md:12 counts now the file's (61 rows) |
| I3 | PASS (fixed) | tests.tsv:40 the superseded ledger row replaced by `load_enters_its_points` |
| I4 | PASS (fixed) | brief.md:83 loop with values; :84 landing-gate with values and its printed line |
| I5 | PASS | stub workspace cargo check 0 errors 0 warnings |
| J1 | PASS | check-quotes.py: nothing |
| J2 | PASS | check-ledger.py: nothing |
| J3 | PASS (fixed) | summary.md FACTORIES now shows the kit in both `new`s and `ProgramsPoint`; `RuleRefusal::Module` added |
| K1 | PASS | dataflow.dot (regenerated by dataflow.py after the fixes): nodes `Bind`, `BindEnv`, `BindService`, `BindService::new`, `Load`, `LoadEnv`, `LoadService`, `LoadService::new`; each service `implements` its trait; `LoadEnv` calls `Parse`, `Lower`, `Instruments`, `BindEnv` calls `Lower`, `Prepare`, `Instruments`; each `new` builds its service and is built by the cli, sdk and probe entries |
| K2 | PASS | dataflow.py: nothing |
| K3 | PASS | probe in the stub check, 0/0 |
| L1 | PASS | leaks.py: nothing |
| L2 | PASS | leaks.py: nothing |
| L3 | PASS | leaks.py: nothing; relations enter as `LinkedLanguage` data (api.txt:47) |
| L4 | PASS | leaks.py, check-graph.py: nothing |
| M1 | PASS | `InputSource`, `Supply`, `RuleReads` name relations by catalog value (api.txt:94-105); a new relation family is data |
| M2 | PASS | `Supply::{Embedded, Filled, Tree, Unavailable}` (api.txt:53-57): nothing assumes the parser fills a relation |
| M3 | PASS | `InputSource::Project` (api.txt:99), `RuleCut` via `Programs::cut` (api.txt:73) |
| M4 | PASS | load (per call) and bind (per worker) are separate calls; a whole-program phase sits between them without a contract change |
| M5 | PASS | `RuleReads.tree` keeps every `TreeNeed` (api.txt:95, 102-105); nothing semantic dropped |
| N1 | PASS (pages) | brief.md:103-104 crate profile + outputs |
| N2 | PASS (pages) | brief.md:103-104 |
| N3 | PASS | brief.md:96 OWNS P38 only: produces no phase clock (n) |
| N4 | PASS | n: start-up not owned (profiling.md section 3, P4 prog n) |
| N5 | PASS | n (P5 prog n) |
| N6 | PASS (pages) | brief.md:103-104 |
| N7 | PASS (pages) | brief.md:90-91 points on the kit's clock slot |
| N8 | PASS (pages) | brief.md:90-91 |
| N9 | PASS (pages) | brief.md:90-91 |
| N10 | PASS | n: runs no workers |
| N11 | PASS (pages) | brief.md:103-104 zero-file run profile |
| N12 | PASS (fixed) | brief.md:83 PRICE_BY_CRATE over fastapi, dagster, hono, ripgrep, root (was root alone, which measures no new crate) |
| N13 | PASS (pages) | brief.md:103-104 |
| N14 | PASS (pages) | brief.md:103-104 |
| N15 | PASS (pages) | brief.md:103-104 |
| N16 | PASS (pages) | brief.md:103-104 (`unsupported` on this host, O5) |
| N17 | PASS (pages) | brief.md:103-104 |
| N18 | PASS (pages) | brief.md:103-104 |
| N19 | PASS (pages) | brief.md:103-104 |
| N20 | PASS (pages) | brief.md:103-104 |
| N21 | PASS (pages) | brief.md:103-104 |
| N22 | PASS | n: not on the per-file path (brief.md:56-57; profiling.md P23 prog n) |
| N23 | PASS | n: touches no cell (brief.md:56-57); see shared change 1 |
| N24 | PASS | n: keeps no answers past the run |
| N25 | PASS (pages) | brief.md:102-103 bench under the collector |
| N26 | PASS (pages) | brief.md:102-103 |
| N27 | PASS (pages) | brief.md:102-103 |
| N28 | PASS (pages) | brief.md:103-104 (domain: 0) |
| N29 | PASS (pages) | brief.md:103-104 (no I/O: 0) |
| N30 | PASS | n: keeps no records |
| N31 | PASS | n: feeds no CHECK_SESSION key (P32 prog n) |
| N32 | PASS | n: counts no node runs |
| N33 | PASS | makes no rows (n); its counts rows carry rules in/out anyway (profiling-beads/8-programs.md Parts) |
| N34 | PASS | refused or accepted shows as rows in less rows out at `programs.load` (locked spec Parts row 1; brief.md:91) |
| N35 | PASS | brief.md:97 N and 4N, three growth measures; profiling.py static nothing |
| N36 | PASS | brief.md:97 `load/*`, `bind/*` through public `new` with `Kit::all_off()` |
| N37 | PASS | brief.md:96 OWNS P38; benchmarks/moves.tsv:428-432 move `verify_cases` path-only, so `bench/<lang>/<linter>` `compile-ms`, `max-case-ms`, `total-ms` still run; see shared change 2 |
| N38 | PASS (pages) | brief.md:103-104 |
| N39 | PASS (pages) | brief.md:103-104 |
| N40 | PASS (pages) | brief.md:90-91 |
| N41 | PASS (pages) | brief.md:90-91 |
| N42 | PASS | tests.tsv:51 `programs_enters_every_point`; profiling.py static nothing |
| N43 | PASS (pages) | brief.md:90-91 |
| N44 | PASS (pages) | brief.md:90-91 |
| N45 | PASS (pages) | brief.md:90-91 |
| N46 | PASS (pages) | brief.md:90-91 |
| N47 | PASS (pages) | brief.md:90-91 |
| N48 | PASS | reads no run counter itself; no clock on its pages (brief.md:100 DO NOT) |
| N49 | PASS (fixed) | api.txt:150, 154, 173-174; sheet.md 5t and 5r environments now carry Instruments; moves.tsv:16 |
| N50 | PASS | api.txt:136-143 `ProgramsPoint` in load/types.rs, `From<ProgramsPoint> for PointName`; brief.md:91 |
| N51 | PASS (fixed) | brief.md:92-94, sheet.md PROFILING section: the cut "No" line completed |
| N52 | PASS | brief.md:95 = profiling-beads/8-programs.md rows 7, 11 (Parse, Lower; Lower, Prepare through the environments) |
| N53 | PASS | brief.md:100; no profile_tools on any page (profiling.py static) |
| N54 | PASS (pages) | composition on `GateKit` (brief.md:90); G1 in brief.md:83 |
| N55 | PASS | brief.md:98 none (no per-step point) |
| N56 | PASS | brief.md:89-104 every label, each command with its result |
| N57 | PASS | sheet.md:670, brief.md:48 and :99 |
| N58 | PASS (fixed) | none above NO LONGER PUBLIC; api.txt:181 reason no longer cites `Timed<T>`; moves.tsv:41 drops the :236 ledger call |
| N59 | PASS (pages) | brief.md:104 |

**Crate: PASS** (every line PASS after the fixes below).

## Fixes made (each tagged `[changed: RECHECK 29 Nov: <line>: ..]`)
- brief.md:33-35 (I4): listing line counts recounted after PROFILING (110: 94, 0, 16), was 100.
- brief.md:39 (C1): environments `Parse, Lower, Instruments` / `Lower, Prepare, Instruments`, was `Profile`.
- brief.md:50-56 (I3, I4): 49 rows, 17 new; the ledger test is `load_enters_its_points`.
- brief.md:83 (N12, I4): PRICE_BY_CRATE over the five workloads, was root alone (root measures no new crate).
- brief.md:84 (I4): landing gate with values and the printed `landing-gate: PASS`.
- brief.md:88 (C5): DO NOT names the kit, not Profile.
- brief.md:93 (N51): the cut NOT MEASURED line completed.
- brief.md:111-113 (I1): 8.10 decided (pick 1), was "open with the owner".
- tests.tsv:40 (I3, I4): `load_records_each_rule_text` (Profile::query, gone) replaced by `load_enters_its_points`.
- summary.md FACTORIES (J3): kit in both `new`s and environments, `ProgramsPoint`; `RuleRefusal::Module`.
- sheet.md 5t (two tree lines) and 5r (N49): environments with Instruments; PROFILING section (N51) cut line completed.
- api.txt:181 (N58, reason text under NO LONGER PUBLIC): no longer cites the withdrawn `Timed<T>`.
- brief.md:12 (I2): move counts from the file (61 rows, 26 rewritten).
- moves.tsv:16 (C1, N49) LoadService with Instruments; moves.tsv:41 (N58) the :236 ledger call is not moved.

## Shared-file changes needed (not edited)
1. profiling.md section 3, row P24, column `prog`: `D` -> `n` (programs touches no cell and drafts no crossing test, brief.md:56-57).
2. benchmarks/sheet.md section 8: name the kept per-rule times, e.g. "`bench/<lang>/<linter>` `python/verify/<rule>` `compile-ms`,
   `max-case-ms`, `total-ms` (verify_cases, moved path-only, moves.tsv:428-432) still run", so N37's "Read: benchmarks sheet" has a
   line to read; REVIEW-CHECKLIST.md G1 cites "benchmarks sheet 5e", which does not exist (the sheet's section 8 is the one).


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| (none) | PASS | no line was FAIL; the shared changes it asked are made: profiling.md:258 (P24 `prog` `n`), benchmarks/sheet.md section 8 (the per-rule times of ryoql, plan, programs), REVIEW-CHECKLIST.md:68 (G1 cites benchmarks sheet section 5 (e) and section 8) |
