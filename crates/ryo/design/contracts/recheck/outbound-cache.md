# RECHECK 29 Nov: outbound/cache

Beads: ryo-fmx3.1.13.23.4.166.14 (profiling-beads/14-cache.md), epic ryo-fmx3.1.13.23.4. Read fresh: api.txt, sheet.md,
summary.md, brief.md, moves.tsv, tests.tsv, the locked spec, and the shared pages each line names. Scripts run from the
contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph, check-workorders,
check-quotes, check-ledger, coverage (0 failures), leaks, dataflow, `profiling.py static outbound/cache`: none prints a line
for this crate. Stub compile: `STUB_LOCK=<2a207464c Cargo.lock> python3 checks/stub-workspace.py <contracts> <scratch>/stubs`
(30 crates, 1064 definitions, 467 impls), then `RUSTFLAGS='-D warnings' cargo check` of all 31 packages (the 30 and
`idiomatic-sh-ryo-probe`) `--all-targets --offline`, cold target dir: 0 errors, 0 warnings.

"At build" below: a line whose script reads the collector's output (`profiling.py outputs`) or a gate run; no output exists
before the build, so the line passes when the work order carries the command with its expected result and the points or
bench it reads are on the listing and brief. "(n)": profiling.md section 3 gives `n` for `cache` and its note holds.

| id | result | file:line | note |
|---|---|---|---|
| A1 | PASS | api.txt:45, :64, :111, :118 | USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC; COUNT fixed (api.txt:27-29) |
| A2 | PASS | api.txt:49-62, brief.md:2 | no use case (pick 5); `CachePoint` is N50's point type; codecs reachable (pick 3, summary.md:123-127) |
| A3 | PASS | api.txt:65, summary.md:122 | cache declares `CachePort`, lint uses it: owner's pick 5 ("as the scheduler does") |
| A4 | PASS | stub compile | adapters and fixtures build (0 errors, 0 warnings) |
| A5 | PASS | api.txt:118-153 | each private item with its reason; stub compile |
| A6 | PASS | api.txt:112-114 | one factory per adapter (discard, file, memory) |
| A7 | PASS | brief.md:55 | `cargo public-api` + `listing-diff.py ryo_cache` prints nothing |
| B1 | PASS | check-plain.py | prints nothing; `Kept::find -> ScopeLookup` (api.txt:70) |
| B2 | PASS | check-plain.py | `KeyField`, `RecordBytes`, `RecordNumber`, `CacheFailure` (api.txt:99-108) |
| B3 | PASS | check-types.py | 0 defined twice |
| B4 | PASS | stub compile | |
| B5 | PASS | sheet.md:516 | no table, column, row or plan type |
| C1 | PASS | api.txt:112-114 | location and kit through the factories, once |
| C2 | PASS | check-di.py | prints nothing |
| C3 | PASS | api.txt:66-69 | `keeps()`, `read()`, `keep(&Kept)` |
| C4 | PASS | api.txt:112-114 | `I` generic; at most two collaborators |
| C5 | PASS | sheet.md:519-521 | lint's `Arc<dyn CachePort>` crossed once per lint call; no `dyn` on a domain trait |
| C6 | PASS | api.txt:112-114 | factories return `impl CachePort`; only edges call them (dataflow.dot:1297, :1327-1328, :1362) |
| C7 | PASS | tests.tsv:20, :57 | the fake runs the case table; lint drives a counting `CachePort` fake |
| D1 | PASS | tm-entries.md:130 | `nu-hex` for outbound |
| D2 | PASS | check-files.py | prints nothing; 5t Files list gains `CachePoint` in types.rs (sheet.md:424) |
| D3 | PASS | sheet.md:427-429 | `records/interface.rs` + `service.rs`, no I/O in domain |
| D4 | PASS | sheet.md:419-429 | no catch-all name; small files |
| D5 | PASS | check-graph.py; sheet.md:510, brief.md:26 | IMPORTS measure = MAY IMPORT measure |
| E1 | FAIL (shared) | tm-violations.md:193 | V12, V67, V85 FIXED (tm-violations.md:92, :147, :165), but section 3's row still reads "missing" though tm-entries.md:129-131 holds the entries |
| E2 | FAIL (shared) | tm-entries.md:129-131 | `crate-cache`, `nu-hex-cache` at the new path; the allowlist (:131) says `allowed-packages = []`, which refuses the `measure` import (sheet.md:510) |
| E3 | PASS | tm-violations.md:193 | no existing entry hard-codes an old path (new crate) |
| E4 | PASS | tm-entries.md:646-650, :388-389, :326 | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`, `test-only-features`, `static-domain-interfaces` drafted with intent and globs |
| F1 | PASS | sheet.md:472-476 | rows 2, 10, 14, 48, 53 each named with what keeps it |
| F2 | PASS | sheet.md:516 | touches no cell |
| F3 | PASS | tests.tsv:26 | allocation test; no hot cell data |
| F4 | PASS (fixed) | brief.md:32-50 | gate cells, bar-cell rule, G1 +0.2%, improvements of gate-outcome.md:444, :448; Django figures now nf139 (brief.md:36-38) |
| G1 | PASS | benchmarks/sheet.md:374; sheet.md:494-499 | `lint_store` restored to cache; lint images unchanged |
| G2 | PASS | sheet.md:507 | the gate reads only the store's size |
| H1 | PASS | sheet.md:14-16 | "What a run keeps for the next run" |
| H2 | PASS | levers.md:82 | L37 ONE-CRATE (cache); L38 is lint's (levers.md:83) |
| I1 | PASS | check-workorders.py | prints nothing |
| I2 | PASS | coverage.py | 0 failures |
| I3 | PASS | tests.tsv:3-58 | every old test carried, restated or dropped with its reason; the case table over file, memory, discard, the fake, `Box<dyn>` |
| I4 | PASS (fixed) | brief.md:55-70, :95-97 | paths made absolute (brief.md:61, :67-70) |
| I5 | PASS | stub compile | 0 errors, 0 warnings |
| J1 | PASS | check-quotes.py | 0 failures |
| J2 | PASS | check-ledger.py | 0 failures |
| J3 | PASS (fixed) | summary.md:63-79, :85, :135 | factories with the kit, `CachePoint`, imports and counts now match api.txt |
| K1 | PASS | dataflow.dot:131-136, :1155-1160, :435, :574 | port, three factories (each implements the port, calls the kit), lint's calls |
| K2 | PASS | dataflow.py | 0 failures |
| K3 | PASS | stub compile | `idiomatic-sh-ryo-probe` checks with `-D warnings` |
| L1 | PASS | leaks.py | 0 leaks |
| L2 | PASS | leaks.py | 0 leaks |
| L3 | PASS | api.txt:9-12 | names no relation, kind or word |
| L4 | PASS | leaks.py, check-graph.py | reads no pack |
| M1 | PASS | api.txt:9-12 | records are bytes under keys; a semantic family is lint's record content |
| M2 | PASS | sheet.md:16-18 | no relation assumed |
| M3 | PASS | sheet.md:322-332 | `KeptScope.whole` keeps the scope-wide answers |
| M4 | PASS | sheet.md:5a (sheet.md:279-307) | read once per call, before any phase |
| M5 | PASS | sheet.md:353-359 | records opaque, nothing folded |
| N1 | PASS (at build) | brief.md:95-97 | bench + profile; not lint-path |
| N2 | PASS (at build) | brief.md:95-97 | |
| N3 | PASS (n) | profiling.md:231 | |
| N4 | PASS (n) | profiling.md:232 | |
| N5 | PASS | brief.md:36-41, :61-64, :89 | warm and one-edit cells |
| N6 | PASS (at build) | brief.md:96-97 | |
| N7 | PASS (at build) | brief.md:81, :97 | points on the listing (api.txt:49-56) |
| N8 | PASS (at build) | brief.md:81, :97 | |
| N9 | PASS (at build) | brief.md:81, :97 | |
| N10 | PASS (n) | profiling.md:238 | |
| N11 | PASS (n) | profiling.md:239 | |
| N12 | PASS | brief.md:68 | `PRICE_BY_CRATE=1` command |
| N13 | PASS (at build) | brief.md:96-97 | |
| N14 | PASS (at build) | brief.md:96-97 | |
| N15 | PASS (at build) | brief.md:96-97 | |
| N16 | PASS (at build) | brief.md:96-97 | |
| N17 | PASS (at build) | brief.md:96-97 | |
| N18 | PASS (at build) | brief.md:96-97 | |
| N19 | PASS (at build) | brief.md:96-97 | |
| N20 | PASS (at build) | brief.md:69, :96-97 | G3 line |
| N21 | PASS (at build) | brief.md:96-97 | |
| N22 | PASS (fixed) | tests.tsv:26 | N and 4N records named |
| N23 | PASS (n) | profiling.md:251 | |
| N24 | PASS (n) | profiling.md:252 | |
| N25 | PASS (at build) | brief.md:96-97 | |
| N26 | PASS (at build) | brief.md:96-97 | |
| N27 | PASS (at build) | brief.md:96-97 | |
| N28 | PASS (at build) | brief.md:96-97 | outbound: I/O expected |
| N29 | PASS (at build) | brief.md:96-97 | |
| N30 | PASS (fixed) | brief.md:37-41, :89 | store cell; Asymptote `store-bytes`, `store-files` named in OWNS |
| N31 | PASS (n) | profiling.md:259 | |
| N32 | PASS (n) | profiling.md:260 | |
| N33 | PASS (n) | profiling.md:261 | |
| N34 | PASS (fixed) | brief.md:82 | outcomes per point from the locked spec (rows 22, 23, 26) |
| N35 | PASS | brief.md:90, :95 | N and 4N, three growth measures |
| N36 | PASS (fixed) | brief.md:90 | one bench per port method over each factory |
| N37 | PASS (n) | profiling.md:265 | |
| N38 | PASS (at build) | brief.md:96-97 | |
| N39 | PASS (at build) | brief.md:96-97 | |
| N40 | PASS (at build) | brief.md:81, :97 | |
| N41 | PASS (at build) | brief.md:81, :97 | |
| N42 | PASS | tests.tsv:59 | `cache_enters_every_point` |
| N43 | PASS (at build) | brief.md:81, :97 | |
| N44 | PASS (at build) | brief.md:81, :97 | |
| N45 | PASS (at build) | brief.md:81, :97 | |
| N46 | PASS (at build) | brief.md:81, :97 | |
| N47 | PASS (at build) | brief.md:81, :97 | |
| N48 | PASS (n) | sheet.md:507 | reads none of build 139's run counters |
| N49 | PASS | api.txt:112-114, brief.md:80 | the three factories take `I: Instruments`, generic |
| N50 | PASS | api.txt:49, :62, brief.md:81 | `CachePoint` and `From<CachePoint> for PointName` |
| N51 | PASS | brief.md:83-87, sheet.md:656-660 | |
| N52 | FAIL (shared) | profiling-beads/14-cache.md:29; brief.md:88 | listing equals the locked spec, but the spec keeps the record format (`Records`, crossed per lint call) private for "one implementation, lever inside the crate", not a per-cell/row/element/token reason (PATTERN.md section 9 rule 5) |
| N53 | PASS | brief.md:59, :93 | no profile_tools; `cargo tree` prints 2 |
| N54 | PASS | brief.md:68; tm-entries.md:647 | G1 command; composed by edges |
| N55 | PASS | brief.md:91 | no per-step point |
| N56 | PASS | brief.md:79-97 | `profiling.py static` prints nothing |
| N57 | PASS | sheet.md:510, brief.md:26, :92 | |
| N58 | PASS | profiling.py static | |
| N59 | PASS (at build) | brief.md:97 | |

Result: FAIL (E1, E2, N52: each needs a shared file; every other line PASS).

## Fixes made

- api.txt:18 IMPORTS measure (J3, N57); api.txt:27-29 the COUNT (64 public lines: 14, 45, 5) (A1, J3).
- brief.md:23 the count (A1, J3); :36-38 the Django cells at gate-outcome.md's nf139 floors (F4); :52 the allowlist names
  measure (E2); :61, :67-70 absolute paths (I4); :74-75 DO NOT allows measure (N57); :82 OUTCOMES (N34); :89 OWNS by key
  with the Asymptote store keys (N30, N56); :90 benches named per port method (N36).
- summary.md:63-79 factories with the kit and `CachePoint`, :85 imports, :135 sizes (J3).
- sheet.md:268, :393 counts; :424 `CachePoint` in the Files list (D2, N50); :514 imports (J3).
- tests.tsv:26 N and 4N (N22).

## Shared-file changes needed

1. tm-entries.md:131: `allowed-packages = []` -> `allowed-packages = ["idiomatic-sh-ryo-measure"]` (E2). The same gap is in
   every engine crate's allowlist (tm-entries.md:115-ish language, :123 store, the languages line, and the others): section
   10 adds measure to `internal-packages` but no allowlist names it, so every crate that imports measure fails its allowlist.
2. tm-violations.md:193: append "[RECHECK 29 Nov: present: tm-entries.md:129-131; was "missing", stale]" to the cache row,
   as corpus's row (:194) was annotated (E1).
3. N52: either profiling-beads/14-cache.md:29 makes the record format a swappable part (`Records` injected through
   `file`/`memory` as a generic, the factories gaining `R: Records`), or PATTERN.md section 9 rule 5 and REVIEW-CHECKLIST N52
   admit "one implementation whose lever lands inside the crate (levers.md ONE-CRATE)" as a reason a part stays private.
4. REVIEW-CHECKLIST.md N34 says "each answer is its own point", while domain/measure counts answers with
   `Instruments::outcome(point, OutcomeName)` (domain/measure api.txt:45) and the locked specs use it; N34 should read
   "each answer is its own point or an outcome counted at its point", and domain/measure should say where a crate names its
   `OutcomeName` values (no literal at a call site, as `<Crate>Point` does for `PointName`).


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E1 | PASS | tm-violations.md:193 (annotated present: tm-entries.md:131-133) |
| E2 | PASS | tm-entries.md:133 (allowlist gains `idiomatic-sh-ryo-measure`) |
| N52 | PASS | outbound/cache/brief.md:89 and sheet.md PROFILING (the record format stays private: every call on it is per row or element, `key` per key, `read` per record, `write` per scope, K kept.rs:640-683, :684-728); profiling-beads/14-cache.md:29 annotated |
