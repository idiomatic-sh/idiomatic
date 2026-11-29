DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the path globs leave this crate for lint (sheet 5df, dataflow.md D19): drop `src/inbound/use_cases/path_globs/**` and `src/outbound/path_globs/**`, the `globset` dependency, the globs fake and contract; their 15 moves.tsv rows and 11 tests.tsv rows are lint's work order now (2 rows dropped: the use-case module file and the `Box<P>` forwarding). The lines of this order that name path globs (MOVE, BUILD's `path_globs`, `globset` under MAY IMPORT, the path-globs contract under TESTS, row 55 under PERF, `PathGlobsFake` under G4, the `globset` grep under DONE WHEN, DECIDED 15.2's one implementation and 15.4's globs fake) now hold for lint; the corpus crate is checked without them.

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus
SHEET: build/ports/stage2/contracts/outbound/corpus/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 62 rows [changed: DATAFLOW 29 Nov: was 79, 17 path-glob rows moved to lint or dropped]; before: 7 path-only, 13 signature, 24 rewritten, 13 restored-main, 22 left-behind)
   f4ae3bd802 crates/ryo/crates/core/src/outbound/corpus/interface.rs        -> src/inbound/use_cases/corpus/interface.rs        signature (CorpusUseCase: inventory(listing), read -> FileVersion, stat, observe_entry, observed)
   2a207464c  .../core/src/outbound/corpus/{corpus.rs, types.rs, errors.rs, adapters/ignore/**} -> src/outbound/corpus/ same names   path-only / signature;
              adapters/ignore/adapter.rs rewritten (no stat of listed paths, one fstat per read, Missing from the read, memoised observe_entry)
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
2. BUILD TO api.txt (71 public lines: 53 USE CASES, 2 PORTS, 16 FACTORIES). The built crate's generated listing must equal it.
   Use cases at ryo_corpus::inbound::use_cases::corpus::interface; factories at ryo_corpus::outbound::corpus::factory (DATAFLOW 29 Nov: path_globs is lint's);
   the two adapters are pub(crate) (no public CorpusAdapter); no Option in a public line; contracts and fakes behind `fixtures`.
3. MAY IMPORT: ryo_language (FilePath, RootPath, SourcePath, EntryObservation, ObservedEntryState, GivenProjectInventory, ByteSlice, Bytes).
   Outside: ignore, thiserror (DATAFLOW 29 Nov: globset is lint's). Not rayon. Dev: tempfile, divan, the crate itself with `fixtures`.
4. TESTS (tests.tsv, 27 rows [changed: DATAFLOW 29 Nov: the 11 path-glob rows are lint's]; before: 31 rows; 30 in this crate: 6 carried, 14 restated (the bench among them), 10 new; plus the SDK's walk_test, carried).
   The corpus contract (5 main rows, 6 new) runs over ignore, memory and the fake (DATAFLOW 29 Nov: the path-globs contract,
   the scan-equality table first, runs in lint over globset and PathGlobsFake).
5. PERF TO HOLD: perf rows 50 (versions shared by identity; FileBytes is a shared handle), 51 (a listed inventory makes no syscall;
   absence from the read) (DATAFLOW 29 Nov: 55, the literal probe and prefix ranges in select, is lint's), 4 and 10 (one Stamp type; no content key in FileVersion).
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: stat-family syscalls on the Tastemaker check at or below 57,985, one worker and ten (old SDK while Tastemaker
   stays pinned); the Tastemaker one-worker CPU cell (floor only) and the Ruff, Oxlint, Clippy CPU and peak cells at build 139
   or better beyond noise; G1 instructions in ryo_corpus no more than +0.2% (fastapi, dagster, hono, ripgrep, root); G3
   allocator calls no more than +0.5%; G4 no CorpusFake or counter symbol (PathGlobsFake: lint's G4, DATAFLOW 29 Nov) in a release image.
   EXPECTED IMPROVEMENTS: none of its own (gate-outcome.md).
6. TASTEMAKER: crate-corpus, nu-hex-corpus, internal-package-allowlist (allowed-packages = ["idiomatic-sh-ryo-language"]).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-corpus --features fixtures -sss > /tmp/ryo_corpus.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_corpus /tmp/ryo_corpus.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-corpus --features fixtures      (the 29 in-crate test rows of tests.tsv pass; none ignored)
   cargo bench -p idiomatic-sh-ryo-corpus --bench performance --no-run
   cargo tree -p idiomatic-sh-ryo-corpus --edges normal --depth 1 | grep 'idiomatic-sh-ryo'    prints itself and idiomatic-sh-ryo-language only
   git grep -n -E 'globset' -- 'crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus/Cargo.toml'    prints nothing (DATAFLOW 29 Nov: the one path-glob implementation is lint's)
   git grep -n -E 'std::fs::(read|metadata|File::open)' -- crates/ryo/crates/application crates/ryo/crates/inbound    prints nothing (one place reads the disk)
   strace -f -c -e trace=%stat,statx,newfstatat,fstat on the tm image over the Tastemaker check (gate window, one worker and ten): stat-family calls at or below 57,985
   tm check crates/ryo    passes crate-corpus, nu-hex-corpus and the allowlist with no new violation
   gate-nocopy.md G1, G3, G4 lines for ryo_corpus print PASS
8. DO NOT: stat a listed path in `inventory`; make a second fstat per read; hash bytes or add a content key; walk with rayon; keep
   PlatformPath, NativeSeparator, with_separator or separator public; expose an adapter type; put the FileProject bridge here (language
   may not import corpus); keep the selection memo here (lint's); add a public item or an Option.

DECIDED: DECISIONS.md 15.1, accepted 29 Nov (owner: accept all picks for now): corpus imports language: same-layer imports allowed when acyclic
DECIDED: DECISIONS.md 15.2, accepted 29 Nov (owner: accept all picks for now): one path-glob implementation, the SDK's, with select
DECIDED: DECISIONS.md 15.3, accepted 29 Nov (owner: accept all picks for now): no content key in FileVersion; the cache hashes
DECIDED: DECISIONS.md 15.4, accepted 29 Nov (owner: accept all picks for now): restore the memory adapter, the corpus fake and the globs fake
DECIDED: DECISIONS.md 15.5, accepted 29 Nov (owner: accept all picks for now): one fstat per read
DECIDED: DECISIONS.md 15.6, accepted 29 Nov (owner: accept all picks for now): one corpus value per root per call; the listing an argument of inventory
```
