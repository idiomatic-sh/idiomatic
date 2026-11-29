FIXES 29 Nov (bead ryo-fmx3.1.13.23.4; sheet section "FIXES 29 Nov"): corpus declares one port, `ryo_corpus::outbound::corpus::interface::CorpusPort` (main's name and place), with its contract beside it; no use case; lint's forwarding adapter, its `CorpusPort` and `factory::corpus` are deleted (inbound/lint's work order). No call changes.
DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the path globs leave this crate for lint (sheet 5df, dataflow.md D19): drop `src/inbound/use_cases/path_globs/**` and `src/outbound/path_globs/**`, the `globset` dependency, the globs fake and contract; their 15 moves.tsv rows and 11 tests.tsv rows are lint's work order now (2 rows dropped: the use-case module file and the `Box<P>` forwarding). The lines of this order that name path globs (MOVE, BUILD's `path_globs`, `globset` under MAY IMPORT, the path-globs contract under TESTS, row 55 under PERF, `PathGlobsFake` under G4, the `globset` grep under DONE WHEN, DECIDED 15.2's one implementation and 15.4's globs fake) now hold for lint; the corpus crate is checked without them.

REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.155; review.md): the contract cases beside the use case (A2), the ignore adapter split under the file-length budget (D4), the disk-call rows in the ignore adapter's tests (I3), the stat gate on the linter images against build 139 re-measured (F4), every DONE WHEN line a command with its result (I1, I4). Lines changed carry `[changed: REVIEW 29 Nov: ..]`.

```
BEAD: ryo-fmx3.1.13.23.5.18            WORKTREE: /workspaces/ryo-build/corpus   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus
SHEET: build/ports/stage2/contracts/outbound/corpus/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 59 rows [changed: RECHECK 29 Nov: I4: recounted by script; was 63] [changed: DATAFLOW 29 Nov: was 79, 17 path-glob rows moved to lint or dropped] [changed: REVIEW 29 Nov: A2: +1, the use case's `fixtures.rs` module file; the contract's destination is `src/inbound/use_cases/corpus/fixtures/contract.rs`]; before: 7 path-only, 13 signature, 24 rewritten, 13 restored-main, 22 left-behind)
   f4ae3bd802 crates/ryo/crates/core/src/outbound/corpus/interface.rs        -> src/outbound/corpus/interface.rs        signature (CorpusPort, at main's place: inventory(listing), read -> FileVersion, stat, observe_entry, observed) [changed: FIXES 29 Nov: pick 5's fix applied to corpus: was -> src/inbound/use_cases/corpus/interface.rs (CorpusUseCase); the four inbound module-file rows go, moves.tsv 59 rows]
   2a207464c  .../core/src/outbound/corpus/{corpus.rs, types.rs, errors.rs, adapters/ignore/**} -> src/outbound/corpus/ same names   path-only / signature;
              adapters/ignore/adapter.rs rewritten (no stat of listed paths, one fstat per read, Missing from the read, memoised observe_entry)
              [changed: REVIEW 29 Nov: D4: adapters/ignore/adapter.rs stays under the 400-line file-length budget (about 414 lines if everything lands in it:
              the tip's 371, minus `listed` and the retry loop, plus the memo, `with_separator`, `Missing` and `FileOrigin`). Two pieces go to
              adapters/ignore/types.rs as trait impls: `impl From<&std::fs::Metadata> for ryo_corpus::Stamp` (the tip's `modified`, `changed`,
              `stamp`, `executable`, ignore/adapter.rs:193-232, :357-371, and request_answers.rs `from_metadata`; `FileOrigin::Disk`) and
              `impl From<PlatformPath<'_>> for ryo_language::FilePath` (values' `with_separator`, the separator from constants.rs)]
   f4ae3bd802 .../values/src/domain/files/{types.rs 1-95, service.rs, constants.rs, service_test.rs} -> outbound/corpus/types.rs and the ignore adapter   signature
   f4ae3bd802 .../core/src/outbound/corpus/{factory.rs, adapters.rs, adapters/memory/**, fixtures.rs, fixtures/fake.rs, fixtures/fake_test.rs} -> same place   restored-main
   2a207464c  .../executor/src/check_session.rs 707-839, check_session/project.rs 284-337,583-628, replay/stored/request_answers.rs 29-60
                                                                         -> the ignore adapter and corpus/types.rs (Stamp)     rewritten (the disk part only)
   (DATAFLOW 29 Nov: the path-globs rows, matching interface/factory/adapters/fixtures, call_cache.rs PathFilter, the SDK's Glob and schemas, are inbound/lint's work order now)
   2a207464c  crates/ryo/crates/core/benches/performance/corpus/bench.rs (+ main's Memory variant) -> benches/performance/corpus/bench.rs
   LEFT BEHIND values files types.rs 96-148 (PlatformPath, NativeSeparator private; FileNumber, SourceView, GlobsMatcher, Matching, Hits, MatchCandidate leave);
               executor Source::seen/is_absent (absence from the read), impl FileProject for Environment (to application/execute, decision 15.1),
               host_columns::executable (Stamp.executable), the slot grouping of `versions` (execute); ryo_matching's three path methods (folded
               privately); the SDK's CallCache (inbound/lint); the tip's orphan adapters/memory.rs and memory-less factory
2. BUILD TO api.txt (66 public lines: 13 USE CASES (the `CorpusPoint` lines), 47 PORTS, 6 FACTORIES, counted by script [changed: RECHECK 29 Nov: A7, J3: + the 13 point lines (PROFILING 29 Nov) and `impl CorpusPort for CorpusFake`; was 52: 0, 47, 5] [changed: FIXES 29 Nov: pick 5's fix applied to corpus: was 47 USE CASES, 0 PORTS]; before: (52 public lines: 47 USE CASES, 0 PORTS, 5 FACTORIES [changed: REVIEW 29 Nov: A7: was "71 public lines: 53 USE CASES, 2 PORTS, 16 FACTORIES", counted before DATAFLOW 29 Nov]). The built crate's generated listing must equal it.
   The port at ryo_corpus::outbound::corpus::interface::CorpusPort, its contract cases beside it at ryo_corpus::outbound::corpus::fixtures::contract (FIXES 29 Nov: pick 5's fix, as the cache's; no use case; lint, the SDK and the command line hold the port directly; was the use case at ryo_corpus::inbound::use_cases::corpus::interface); factories at ryo_corpus::outbound::corpus::factory (DATAFLOW 29 Nov: path_globs is lint's);
   the two adapters are pub(crate) (no public CorpusAdapter); no Option in a public line; contracts and fakes behind `fixtures`.
3. MAY IMPORT: ryo_language (FilePath, RootPath, SourcePath, EntryObservation, ObservedEntryState, GivenProjectInventory, ByteSlice, Bytes).  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   Outside: ignore, thiserror (DATAFLOW 29 Nov: globset is lint's). Not rayon. Dev: tempfile, divan, the crate itself with `fixtures`.
4. TESTS (tests.tsv, 30 rows [changed: RECHECK 29 Nov: I4: + `corpus_enters_every_point`, `a_listed_inventory_enters_no_walk_point`, `inventory_and_read_allocations_per_file_do_not_grow_with_n`; was 27] [changed: DATAFLOW 29 Nov: the 11 path-glob rows are lint's]; before: 31 rows; 30 in this crate: 6 carried, 14 restated (the bench among them), 10 new; plus the SDK's walk_test, carried).
   The corpus contract (5 main rows, 3 new) runs over ignore, memory and the fake; [changed: REVIEW 29 Nov: I3: the rows that count disk calls
   (no syscall in a listed inventory, one disk lookup per path, one fstat per read, one identity per path) are rows of the ignore adapter's
   adapter_test.rs, counted by a `#[cfg(test)]` counter field of `CorpusIgnoreAdapter` (instance-owned: `stateless-adapters` refuses a static)
   that every stat, metadata and fstat call of the adapter goes through; a contract over `&impl CorpusPort` cannot read one] (DATAFLOW 29 Nov: the path-globs contract,
   the scan-equality table first, runs in lint over globset and PathGlobsFake).
5. PERF TO HOLD: perf rows 50 (versions shared by identity; FileBytes is a shared handle), 51 (a listed inventory makes no syscall;
   absence from the read) (DATAFLOW 29 Nov: 55, the literal probe and prefix ranges in select, is lint's), 4 and 10 (one Stamp type; no content key in FileVersion).
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: stat-family syscalls of the fastapi, hono and ripgrep linter runs (one worker) at or below build 139's, both
   counted in the same run [changed: REVIEW 29 Nov: F4: was "on the Tastemaker check at or below 57,985, one worker and ten (old
   SDK while Tastemaker stays pinned)": a recorded figure, and the `tm` image of the new tree is Tastemaker on the pinned old SDK
   (gate-outcome.md:56-58), so it never calls this crate; the linter images do, through the new SDK]; the Tastemaker one-worker CPU
   cell (floor only) and the Ruff, Oxlint, Clippy CPU and peak cells at build 139 or better beyond noise; G1 instructions in ryo_corpus no more than +0.2% (fastapi, dagster, hono, ripgrep, root); G3
   allocator calls no more than +0.5%; G4 no CorpusFake or counter symbol (PathGlobsFake: lint's G4, DATAFLOW 29 Nov) in a release image.
   EXPECTED IMPROVEMENTS: none of its own (gate-outcome.md).
6. TASTEMAKER: crate-corpus, nu-hex-corpus, internal-package-allowlist (allowed-packages = ["idiomatic-sh-ryo-language"]); promise 1 (one
   place touches source files) is held by nu-hex's `io-at-boundary` (no file system outside `**/adapters/**`) and the DONE WHEN `git grep`
   [changed: REVIEW 29 Nov: E4: was a new rule `one-place-touches-source-files` (tests.tsv), drafted nowhere].
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-corpus --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-corpus --features fixtures -sss > /tmp/ryo_corpus.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_corpus /tmp/ryo_corpus.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
      cargo test -p idiomatic-sh-ryo-corpus --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      git grep -n -E 'globset' -- 'crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus/Cargo.toml'    prints nothing (DATAFLOW 29 Nov: the one path-glob implementation is lint's)
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo test -p idiomatic-sh-ryo-corpus --features fixtures      exit 0: the 27 in-crate test rows of tests.tsv pass by name, none ignored [changed: RECHECK 29 Nov: I4: 30 rows less the SDK's walk_test, the bench and the Tastemaker row; was 24] [changed: REVIEW 29 Nov: I4: was "29"; 27 rows less the SDK's walk_test, the bench and the Tastemaker row]
      cargo bench -p idiomatic-sh-ryo-corpus --bench performance --no-run      exit 0 [changed: REVIEW 29 Nov: I4: the expected result stated]
      cargo tree -p idiomatic-sh-ryo-corpus --edges normal --depth 1 | grep 'idiomatic-sh-ryo'    prints itself, idiomatic-sh-ryo-language and idiomatic-sh-ryo-measure only  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
      git grep -n -E 'std::fs::(read|metadata|File::open)' -- crates/ryo/crates/application crates/ryo/crates/inbound    prints nothing (one place reads the disk)
      for arm in b139:/workspaces/ryo-reference-images/2a207464c new:$NEW_IMAGES; do eval "$(bash /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/tip-pack.sh 2a207464c)"; ONE_PATH_IMAGES=${arm#*:} strace -f -c -e trace=%stat,statx,newfstatat,fstat -o /tmp/ryo_corpus.stat.${arm%%:*} python3 -IB /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price.py gate ryo-corpus-stat-${arm%%:*} fastapi hono ripgrep; done      both runs exit 0 (findings equal), and the `total` calls of /tmp/ryo_corpus.stat.new are at or below those of /tmp/ryo_corpus.stat.b139 ($NEW_IMAGES: the new tree's images.sh folder) [changed: REVIEW 29 Nov: I4, F4: was "strace ... on the tm image over the Tastemaker check (gate window, one worker and ten): stat-family calls at or below 57,985", prose and a recorded figure over an image that runs the pinned old SDK]
      tm check crates/ryo    passes crate-corpus, nu-hex-corpus and the allowlist with no new violation
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py $TAG; done      the ryo_corpus:: row within +0.2% of build 139 on each (a crate under 1% of the total is judged inside the total; gate-nocopy.md G1); $TAG: the PRICE_COMPARE_TAG the integrator gave price-line-run.py [changed: REVIEW 29 Nov: I1: was "gate-nocopy.md G1, G3, G4 lines for ryo_corpus print PASS", not a command]
      for p in fastapi dagster hono ripgrep root; do python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py $TAG $p; done      exit 0 on each (allocator calls no more than +0.5%, gate-nocopy.md G3)
      nm --defined-only $NEW_IMAGES/tm $NEW_IMAGES/vec $NEW_IMAGES/vec_ts $NEW_IMAGES/vec_rust | grep -cE 'CorpusFake|Crossings|CountingStore|CountingAllocator'      prints 0 (gate-nocopy.md G4)
8. DO NOT: stat a listed path in `inventory`; make a second fstat per read; hash bytes or add a content key; walk with rayon; keep
   PlatformPath, NativeSeparator, with_separator or separator public; expose an adapter type; put the FileProject bridge here (language
   may not import corpus); keep the selection memo here (lint's); add a public item or an Option.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/15-corpus.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `factory::ignore`, `factory::memory`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_measure::InstrumentsOff` in the product and gate images)  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: `corpus.inventory` (`Inventory`); `corpus.inventory.walk` (`InventoryWalk`); `corpus.read` (`Read`) (per step); `corpus.stat` (`Stat`) (per step); `corpus.observe_entry` (`ObserveEntry`) (per step); `corpus.observed` (`Observed`)
      OUTCOMES (`instruments.outcome(point, OutcomeName(..))`, profiling-beads/15-corpus.md): at `corpus.read`: `read`, `missing`, `unreadable`, `unstable`, `too_large` (the answer and the four `CorpusError` variants); at `corpus.stat`: `found`, `missing`; at `corpus.observe_entry`: `file`, `directory`, `nothing`  [changed: RECHECK 29 Nov: N34: the locked spec's outcomes, each counted at its point]
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      inventory: one walked entry's metadata: none: per-element
      inventory: a listed path observed (`observed`): none: per-element
      read: the stability check (`agree`): none: per-element
      `FileBytes::bytes` (the bytes lent): none: per-element
   SWAPPABLE PARTS: the corpus itself (disk or given) -> already: the edge picks `ignore` or `memory`; lint holds `Box<dyn CorpusPort>`
   OWNS: P29 (stat family, row 51)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public factories (`ignore`, `memory`) with `InstrumentsOff::new()` and its `fixtures`: `inventory_and_read`, `stat`, `observe_entry`, `observed`, over both adapters [changed: RECHECK 29 Nov: N36: every call of the port, the crate having no use case; was `inventory_and_read` alone], each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE:
      `corpus.read` (per file version): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; the stat-family syscall count (`strace -f -c`, row 51) unchanged. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `corpus.observe_entry` (per project lookup): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `corpus.stat` (per path checked on a warm run): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; the warm cells (P5) hold. [changed: SIMPLER 29 Nov: owner "simplify it"]
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator) [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-corpus --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_corpus --by-crate --observers all --out /tmp/ryo_corpus-profile   exits 0 and writes /tmp/ryo_corpus-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/corpus && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_corpus-profile --crate ryo_corpus   prints nothing

DECIDED: DECISIONS.md 15.1, accepted 29 Nov (owner: accept all picks for now): corpus imports language: same-layer imports allowed when acyclic
DECIDED: DECISIONS.md 15.2, accepted 29 Nov (owner: accept all picks for now): one path-glob implementation, the SDK's, with select
DECIDED: DECISIONS.md 15.3, accepted 29 Nov (owner: accept all picks for now): no content key in FileVersion; the cache hashes
DECIDED: DECISIONS.md 15.4, accepted 29 Nov (owner: accept all picks for now): restore the memory adapter, the corpus fake and the globs fake
DECIDED: DECISIONS.md 15.5, accepted 29 Nov (owner: accept all picks for now): one fstat per read
DECIDED: DECISIONS.md 15.6, accepted 29 Nov (owner: accept all picks for now): one corpus value per root per call; the listing an argument of inventory
```
