DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-cache
SHEET: build/ports/stage2/contracts/outbound/cache/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 80 rows: 1 path-only, 5 signature, 27 rewritten, 1 restored-main, 9 from-branch, 37 left-behind)
   f4ae3bd802 crates/ryo/crates/core/src/outbound/lint_store/interface.rs 26-39,95-106 -> src/inbound/use_cases/cache/interface.rs   rewritten (CacheUseCase: keeps, read, keep)
   new        src/inbound/use_cases/cache/use_case.rs                                    the Box<C> forwarding impl
   f4ae3bd802 .../lint_store/{types.rs, errors.rs, factory.rs}       -> src/outbound/cache/ same names    signature (CacheKeeping, CacheLocation, CacheError, CacheFailure; postcard -> file)
   f4ae3bd802 .../lint_store/adapters/{discard, memory}/             -> src/outbound/cache/adapters/{discard, memory}/   rewritten over Kept
   ba657e79b  crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs (claude/kept-cache-findings-only)
              640-728 load/publish  -> adapters/file/{adapter.rs, schemas.rs}; 25-29 -> adapters/file/constants.rs; 43,47-69 -> domain/records/types.rs;
              65-69,179-186,376-381 -> domain/records/kept/value.rs; 374,422-425 -> key_writer/value.rs; 525-542 -> record_reader/value.rs;
              479-488 -> record_writer/value.rs; the records service and crate-internal Records trait are new (5u)
   f4ae3bd802 .../lint_store/fixtures/{contract.rs, fake.rs, fake_test.rs} -> src/outbound/cache/fixtures/ (cfg test)   rewritten
   f4ae3bd802 crates/ryo/crates/core/benches/performance/lint_store/bench.rs -> benches/performance/cache/bench.rs   restored-main
   LEFT BEHIND main lint_store/adapters/postcard/** and ReadStore/OldRowBatch, fixtures/{handed, tables}.rs, values domain/stores (no table or word kept);
               tip executor replay/stored.rs, stored/{request_answers, shards}.rs, stored_block.rs (whole-session store, decision 14.1);
               tip sdk session/call_cache.rs (lint's); K's plan/replay/remember/execute/answer codecs (to inbound/lint), tree walk (dropped),
               build_identity (to the edge, decision 14.2), files_evaluated (SDK hooks)
2. BUILD TO api.txt (44 public lines: 38 USE CASES, 0 PORTS, 6 FACTORIES). The built crate's generated listing must equal it.
   The trait is ryo_cache::inbound::use_cases::cache::interface::CacheUseCase; factories at ryo_cache::outbound::cache::factory::*;
   no public line returns or holds an Option; no fixture is public.
3. MAY IMPORT: no Ryo crate. Outside: blake3, thiserror. Dev: tempfile, divan, a counting global allocator in the test (no new crate).
4. TESTS (tests.tsv, 41 rows; 25 in this crate: 4 carried, 5 restated, 16 new). The contract (4 carried main cases, the damaged case
   restated, 7 new) runs over file, memory, discard, the fake and Box<dyn CacheUseCase> over each. The other 16 rows are end-to-end
   proofs carried by the edges/sdk, edges/cli, inbound/lint and Tastemaker work orders; they must also pass before this crate is done.
5. PERF TO HOLD: perf rows 2 (store holds findings only: no plan, table or frontier block crosses), 10 (keys made only when keeps() is
   Keeps; one key per distinct rule text), 14 (read once, look-ups before any program is prepared; an unchanged keep writes nothing;
   full scope hit replays the cross-file rules), 53 (K behind the use case). Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: Django warm rerun and one edit no worse than build 139's own 68.8 ms and 2,469 ms CPU (window-warm.py, one
   worker, stub-compile.md) beyond noise; the Tastemaker kept store no larger than build 139's 2,482,937 bytes beyond its byte
   spread (floor only: the check measures the old SDK); warm, one-edit and store cells on fastapi, pandas, dagster, hono, vite,
   ripgrep, clap at build 139 or better beyond noise; G1 instructions in ryo_cache no more than +0.2%; G3 allocator calls no
   more than +0.5%.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md, row 53, K at ba657e79b): store Django 305 MB -> 2.6 MB, pandas
   390 MB -> 2.7 MB, fastapi 59 MB -> 0.84 MB; one edit Django 2,469 -> 475 ms, pandas 389 ms, fastapi 301 ms; warm fastapi
   23 ms, pandas 51 ms; Django warm 68.8 ms at most (K measured 87 ms: section 5b' is owed). Best measured, not restored: the
   5e10c3cbd store (0.69 MB Django) and one edit (154 ms), which replayed cross-file findings (decision 5).
6. TASTEMAKER: crate-cache, nu-hex-cache, internal-package-allowlist (allowed-packages = []); the shared rules one-cache-one-engine and
   digest-not-stamp-alone as they are; the SDK spec's ryo::linter::Cache re-export unchanged.
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-cache -sss > /tmp/ryo_cache.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_cache /tmp/ryo_cache.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-cache            (the 25 in-crate rows of tests.tsv pass; none ignored)
   cargo test -p idiomatic-sh-ryo-sdk --test lint_cache    (the 11 SDK rows pass)
   cargo bench -p idiomatic-sh-ryo-cache --bench performance --no-run
   cargo tree -p idiomatic-sh-ryo-cache --edges normal --depth 1 | grep -c 'idiomatic-sh-ryo'    prints 1 (itself only)
   git grep -n -E 'check_session::replay::stored|stored_block|Cache::Session|LintStorePort|ReadStore' -- crates/ryo    prints nothing
   codex/lane.sh timing python3 build/tm-int/scripts/window-warm.py <tag>-new OUTDIR django pandas fastapi dagster hono vite ripgrep clap check
                                                    (three repetitions after wait-timing-window.sh, as stub-compile.md section 4; medians against
                                                    build 139's op-stub110-b139-r{1,2,3}-warm.json: warm and one-edit cells within the bars of 5)
   tm check crates/ryo    passes crate-cache, nu-hex-cache and the allowlist with no new violation
   gate-nocopy.md G1 and G3 lines for ryo_cache print PASS
8. DO NOT: keep a table, column, plan, frontier block or cross-file contribution (decision 14.5, made); add a second store or a
   bench-hooks session mode; type a record (records are bytes; what they say is lint's); hash every read or keep a stamp shortcut;
   walk the tree into a scope key; make the build identity inside the crate; write on an unchanged keep; import a Ryo crate; add a
   public item or an Option.

DECIDED: DECISIONS.md 14.1, accepted 29 Nov (owner: accept all picks for now): drop the whole-session store rather than keep it under bench-hooks
DECIDED: DECISIONS.md 14.2, accepted 29 Nov (owner: accept all picks for now): the edge makes the build identity once, build id else blake3 of the executable
DECIDED: DECISIONS.md 14.3, accepted 29 Nov (owner: accept all picks for now): a full scope hit replays the cross-file rules; taken into the draft by review B6, now agreed; write the test that editing any one file reruns them all
DECIDED: DECISIONS.md 14.4, accepted 29 Nov (owner: accept all picks for now): records are bytes the cache frames
Not blocking: 14.5 made 28 Nov; 14.6 is the gate cell of line 5.
```
