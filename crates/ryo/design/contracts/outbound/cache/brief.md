DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 5: the cache declares `CachePort` (src/outbound/cache/interface.rs) and lint holds it as `Arc<dyn ryo_cache::CachePort>`; no `src/inbound/`, no use case, no forwarding adapter in lint. Pick 3: the key maker and the record writer and reader stay public (A2: the one builder and reader of a reachable type).

```
BEAD: ryo-fmx3.1.13.23.5.17            WORKTREE: /workspaces/ryo-build/cache   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-cache
FLAGS: F4: `CachePort::keeps`, `CacheKeeping` and the `cache.keeps` point (`CachePoint::Keeps`) are removed: build no `keeps`; "keys made only when the cache keeps" now holds by the adapter lint is handed (`kept_run::factory::off()` makes no key). [changed: FLAGS 29 Nov: F4]
SHEET: build/ports/stage2/contracts/outbound/cache/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 94 rows: 1 path-only, 5 signature, 27 rewritten, 1 restored-main, 9 from-branch, 51 left-behind) [changed: REVIEW 29 Nov: I2: was 80 rows, 37 left-behind, before the CONSIST and FACT coverage rows]
   f4ae3bd802 crates/ryo/crates/core/src/outbound/lint_store/interface.rs 26-39,95-106 -> src/outbound/cache/interface.rs   rewritten (CachePort: keeps, read, keep; with the Box<C> forwarding impl)  [changed: PICKS 29 Nov: pick 5: the cache declares one port, `CachePort`, and lint uses it directly (cache 14.8): was src/inbound/use_cases/cache/{interface, use_case}.rs, CacheUseCase]
   f4ae3bd802 .../lint_store/{types.rs, errors.rs, factory.rs}       -> src/outbound/cache/ same names    signature (CacheKeeping, CacheLocation, CacheError, CacheFailure; postcard -> file)
   f4ae3bd802 .../lint_store/adapters/{discard, memory}/             -> src/outbound/cache/adapters/{discard, memory}/   rewritten over Kept
   ba657e79b  crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs (claude/kept-cache-findings-only)
              640-728 load/publish  -> adapters/file/{adapter.rs, schemas.rs}; 25-29 -> adapters/file/constants.rs; 43,47-69 -> domain/records/types.rs;
              65-69,179-186,376-381 -> domain/records/kept/value.rs; 374,422-425 -> key_writer/value.rs; 525-542 -> record_reader/value.rs;
              479-488 -> record_writer/value.rs; the records service and crate-internal Records trait are new (5u)
   f4ae3bd802 .../lint_store/fixtures/{contract.rs, fake.rs, fake_test.rs} -> src/outbound/cache/fixtures/ (cfg test)   rewritten  [changed: PICKS 29 Nov: pick 5: at the port again]
              [changed: REVIEW 29 Nov: A2: beside the use case they prove, so use-case-methods reads CacheUseCase as a contract; was src/outbound/cache/fixtures/]
   f4ae3bd802 crates/ryo/crates/core/benches/performance/lint_store/bench.rs -> benches/performance/cache/bench.rs   restored-main
   LEFT BEHIND main lint_store/adapters/postcard/** and ReadStore/OldRowBatch, fixtures/{handed, tables}.rs, values domain/stores (no table or word kept);
               tip executor replay/stored.rs, stored/{request_answers, shards}.rs, stored_block.rs (whole-session store, decision 14.1);
               tip sdk session/call_cache.rs (lint's); K's plan/replay/remember/execute/answer codecs (to inbound/lint), tree walk (dropped),
               build_identity (to the edge, decision 14.2), files_evaluated (SDK hooks)
2. BUILD TO api.txt (64 public lines: 14 USE CASES (`CachePoint`, its variants and impls), 45 PORTS, 5 FACTORIES) [changed: RECHECK 29 Nov: A1, J3: was "50 public lines: 0 USE CASES", before the 14 PROFILING lines] [changed: PICKS 29 Nov: pick 5: was 45 USE CASES, 0 PORTS] [changed: REVIEW 29 Nov: A1: was 44 (38, 0, 6)]. The built crate's generated listing must equal it.
   The trait is ryo_cache::outbound::cache::interface::CachePort (PICKS 29 Nov, pick 5; was ryo_cache::inbound::use_cases::cache::interface::CacheUseCase); factories at ryo_cache::outbound::cache::factory::*;
   no public line returns or holds an Option; no fixture is public.
3. MAY IMPORT: no Ryo crate. Outside: blake3, thiserror. Dev: tempfile, divan, a counting global allocator in the test (no new crate).  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
4. TESTS (tests.tsv, 56 rows; 27 in this crate: 4 carried, 6 restated, 17 new; 11 dropped with the whole-session store). The contract
   (src/outbound/cache/fixtures/contract.rs: 4 carried main cases, the damaged case and the restored-rows case restated, 7 new)
   runs over file, memory, discard, the fake and Box<dyn CachePort> over each. The other 18 rows are end-to-end proofs carried by the
   edges/sdk, edges/cli, inbound/lint and Tastemaker work orders and the listing check; they must also pass before this crate is done.
   [changed: REVIEW 29 Nov: I3: was "41 rows; 25 in this crate"; the stamp test is dropped (no stamp rule), the hosted-identity rows go to key_writer/value_test.rs]
5. PERF TO HOLD: perf rows 2 (store holds findings only: no plan, table or frontier block crosses), 10 (keys made only when keeps() is
   Keeps; one key per distinct rule text), 14 (read once, look-ups before any program is prepared; an unchanged keep writes nothing;
   full scope hit replays the cross-file rules), 53 (K behind the use case). Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: Django warm rerun and one edit no worse than build 139's own nf139 85.8 ms and 2,313.2 ms (gate-outcome.md;
   NF 6.67% and 6.05%; window-warm.py, one worker) beyond that noise floor [changed: RECHECK 29 Nov: F4: was "68.8 ms and
   2,469 ms CPU (stub-compile.md)", the figures before gate-outcome.md's FIXES 29 Nov nf139 floors]; the Tastemaker kept store no larger than build 139's 2,482,937 bytes beyond its byte
   spread (floor only: the check measures the old SDK); warm, one-edit and store cells on fastapi, pandas, dagster, hono, vite,
   ripgrep, clap at build 139 or better beyond noise; G1 instructions in ryo_cache no more than +0.2%; G3 allocator calls no
   more than +0.5%.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md, row 53, K at ba657e79b): store Django 305 MB -> 2.6 MB, pandas
   390 MB -> 2.7 MB, fastapi 59 MB -> 0.84 MB; one edit Django 2,469 -> 475 ms, pandas 389 ms, fastapi 301 ms; warm fastapi
   23 ms, pandas 51 ms; Django warm at build 139 within its floor (gate-outcome.md: nf139 85.8 ms, NF 6.67%; K measured 87 ms, +1.35%, inside it; section 5b' is part of the draft) [changed: FIXES 29 Nov: a timing floor no lower than its passes' spread; was "Django warm 68.8 ms at most (K measured 87 ms: section 5b' is owed)"]. Best measured, not restored: the
   5e10c3cbd store (0.69 MB Django) and one edit (154 ms), which replayed cross-file findings (decision 5).
   Also (gate-outcome.md rows for dagster, hono, vite, ripgrep, clap, and the improvements table): dagster warm rerun below build 139's
   (K's look-up before any preparation; not measured on K), dagster one edit below build 139's (about 1.8 s by Django's ratio), dagster
   store a few MB (findings only); hono, vite, ripgrep and clap one edit below build 139's (K keeps no session; not measured); perf row 10,
   keys made only when the cache keeps: the +600 M instructions of per-request hashing gone (Root go, the check after the move; benches
   not measured). Each shows in its own cell of the window-warm.py run below; one that does not is OWED.
   [changed: REVIEW 29 Nov: F4: these improvements gate-outcome.md assigns to outbound/cache were not listed]
6. TASTEMAKER: crate-cache, nu-hex-cache, internal-package-allowlist (allowed-packages = ["idiomatic-sh-ryo-measure"]: tm-entries.md's line still reads `[]`, a shared change reported in recheck/outbound-cache.md) [changed: RECHECK 29 Nov: E2: was "allowed-packages = []", which refuses the measure import of item 3]; the shared rules one-cache-one-engine and
   digest-not-stamp-alone as they are; the SDK spec's ryo::linter::Cache re-export unchanged.
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; REV = the branch head under test; OUTDIR = its images, built by one-engine/scripts/build.sh REV OUTDIR):
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-cache --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-cache -sss > /tmp/ryo_cache.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_cache /tmp/ryo_cache.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
      cargo test -p idiomatic-sh-ryo-cache --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo test -p idiomatic-sh-ryo-cache            (the 27 in-crate rows of tests.tsv pass; none ignored)
      cargo test -p idiomatic-sh-ryo-sdk --test lint_cache    (the 11 SDK rows pass)
      cargo bench -p idiomatic-sh-ryo-cache --bench performance --no-run    builds the restored bench over file, memory and discard; exits 0 [changed: REVIEW 29 Nov: I4: expected result stated]
      cargo tree -p idiomatic-sh-ryo-cache --edges normal --depth 1 | grep -c 'idiomatic-sh-ryo'    prints 2 (itself and idiomatic-sh-ryo-measure)  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
      git grep -n -E 'check_session::replay::stored|stored_block|Cache::Session|LintStorePort|ReadStore' -- crates/ryo    prints nothing
      bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh timing python3 /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-warm.py cache-gate-new $OUTDIR django pandas fastapi dagster hono vite ripgrep clap check
                                                       [changed: RECHECK 29 Nov: I4: absolute paths; was `codex/lane.sh .. build/tm-int/scripts/..`, two different bases]
                                                       (three repetitions after wait-timing-window.sh, as stub-compile.md section 4; medians against
                                                       build 139's op-stub110-b139-r{1,2,3}-warm.json: warm and one-edit cells within the bars of 5)
                                                       [changed: REVIEW 29 Nov: I4: was `<tag>-new OUTDIR`, placeholders]
      tm check crates/ryo    passes crate-cache, nu-hex-cache and the allowlist with no new violation
      PRICE_COMPARE_TAG=cache-gate python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-line-run.py $REV $OUTDIR cg fastapi dagster hono ripgrep root    writes the old and entry traces, three passes each; exits 0 (findings equal)
      PRICE_BY_CRATE=1 MECH_PROJECT=fastapi python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py cache-gate    prints CRATE ryo_cache within +0.2% or below floor; exits 0 (G1; again with MECH_PROJECT=dagster)
      python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py cache-gate fastapi    prints MALLOC fastapi delta no more than +0.5%; exits 0 (G3; again with dagster)
                                                       [changed: RECHECK 29 Nov: I4: absolute paths; was `one-engine/scripts/..`, relative to no stated directory]
                                                       [changed: REVIEW 29 Nov: I1, I4: was "gate-nocopy.md G1 and G3 lines for ryo_cache print PASS", not a command; the commands are gate-nocopy.md's G1 steps 1 and 3 and G3]
8. DO NOT: keep a table, column, plan, frontier block or cross-file contribution (decision 14.5, made); add a second store or a
   bench-hooks session mode; type a record (records are bytes; what they say is lint's); hash inside a corpus read (M30: only a keeping
   run's KeyWriter hashes, every listed file's bytes into its key, as K) or keep a stamp shortcut (sheet 11, FACT 29 Nov; M26)
   [changed: REVIEW 29 Nov: I1: was "hash every read or keep a stamp shortcut", which with no stamp shortcut left no way to make a file key];
   walk the tree into a scope key; make the build identity inside the crate; write on an unchanged keep; import a Ryo crate other
   than measure [changed: RECHECK 29 Nov: N57: was "import a Ryo crate", which forbade item 3's measure import]; add a
   public item or an Option.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/14-cache.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `factory::discard`, `factory::file`, `factory::memory`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_measure::InstrumentsOff` in the product and gate images)  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: `cache.keeps` (`Keeps`); `cache.read` (`Read`); `cache.read.io` (`ReadIo`); `cache.read.decode` (`ReadDecode`); `cache.keep` (`Keep`); `cache.keep.encode` (`KeepEncode`); `cache.keep.io` (`KeepIo`)
      OUTCOMES (each answer counted at its point through `Instruments::outcome`, domain/measure api.txt:45, so its count appears in the counts rows; profiling-beads/14-cache.md rows 22, 23, 26): `cache.keeps` keeps / discards; `cache.read` found / empty / unreadable; `cache.keep` written / unchanged / unwritable  [changed: RECHECK 29 Nov: N34: the answers were in the locked spec, not in the work order]
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      `Kept::find` (a scope looked up): none: per-element
      `Kept::put`: none: per-element
      `KeyWriter::field` / `key` (blake3 over key fields): none: per-element
      `RecordWriter::number`/`bytes`, `RecordReader::number`/`bytes`: none: per-element
   SWAPPABLE PARTS: the store itself (file, memory, discard) -> already: the edge picks a factory and lint holds `Arc<dyn CachePort>` (decision 8)
      the record format (`Records`, crate-internal) stays private: every call on it is per row or element (`key` per key, `read` per record, `write` per scope; K kept.rs:640-683 `load` reads each record in a loop, :684-728 `publish` writes per scope), so it is not a part worth injecting (PATTERN.md section 9 rule 5) [changed: RECHECK-SHARED 29 Nov: N52: the one line that proves it, decided from the code; profiling-beads/14-cache.md:29 annotated]
   OWNS: P5 `warm_cpu warm_wall edit_cpu edit_wall` (window-warm.py cells; Asymptote `warm-cpu-s`, `edited-cpu-s`), P31 the `store` cell (gate-window.py; Asymptote `store-bytes`, `store-files` seeded), each unchanged from build 139  [changed: RECHECK 29 Nov: N30, N56: was "P5, P31", ids without the keys]
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public factories with `InstrumentsOff::new()` and its `fixtures`: main's `lint_store` restored as `cache/keeps`, `cache/read`, `cache/keep`, `cache/keep_unchanged`, each over `file`, `memory`, `discard` (every `CachePort` method), each at N and 4N scopes printing ns-per-element, ns-per-element-4n, growth-percent  [changed: RECHECK 29 Nov: N36: the benches named, one per port method; was "main's `lint_store` restored over `file`, `memory`, `discard`"] [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE: none (no per-step point)
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator) [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-cache --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_cache --by-crate --observers all --out /tmp/ryo_cache-profile   exits 0 and writes /tmp/ryo_cache-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/cache && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_cache-profile --crate ryo_cache   prints nothing

DECIDED: DECISIONS.md 14.1, accepted 29 Nov (owner: accept all picks for now): drop the whole-session store rather than keep it under bench-hooks
DECIDED: DECISIONS.md 14.2, accepted 29 Nov (owner: accept all picks for now): the edge makes the build identity once, build id else blake3 of the executable
DECIDED: DECISIONS.md 14.3, accepted 29 Nov (owner: accept all picks for now): a full scope hit replays the cross-file rules; taken into the draft by review B6, now agreed; write the test that editing any one file reruns them all
DECIDED: DECISIONS.md 14.4, accepted 29 Nov (owner: accept all picks for now): records are bytes the cache frames
Not blocking: 14.5 made 28 Nov; 14.6 is the gate cell of line 5.
```
