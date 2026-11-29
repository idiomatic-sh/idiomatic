```
BEAD: ryo-fmx3.1.13.23.4.166.22            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-measure
SHEET: build/ports/stage2/contracts/domain/measure/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 49 rows [changed: RECHECK-SHARED 29 Nov: O3: + the allocator's value_test.rs; was 46] [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: + `fixtures/ticking_run_counters.rs` and its `service.rs`; was 47]: all new; no build 139 file moves here: the dormant ledger is left behind by domain/operators, O2)  [changed: PROFILING 29 Nov: aligned with profiling-beads/22-measure.md]
   -          new                                                      -> Cargo.toml, src/lib.rs, src/instruments{.rs, /interface.rs, /service.rs, /types.rs, /kit.rs, /kit/value.rs}
   -          new                                                      -> src/<tool>{.rs, /interface.rs, /service.rs} for the nine tools (clock .. hardware, run_counters)
   -          new                                                      -> src/allocations/{types.rs, counting_allocator.rs, counting_allocator/value.rs}, src/fixtures{.rs, /recording_counts/.., /contract.rs}, benches/performance.rs  [changed: RECHECK-SHARED 29 Nov: O3: the allocator left fixtures/]
2. BUILD TO api.txt (every line new: `Instruments` with its 10 associated types and 13 methods, 7 value types, 9 tool contracts, 9 Offs,
   `Kit`, `KitStart`, `AllOff`, the std-only `CountingAllocator`, and behind `fixtures` `RecordingCounts`, `RecordingKit`, the contract checks) [changed: RECHECK-SHARED 29 Nov: O3: the allocator in the crate proper]. The built
   crate's generated listing must equal it. Every Off is a unit struct; its `enter`, `leave` are `#[inline]` and empty and `lines` answers
   `MeterLines(Vec::new())`. `Kit`'s `enter` starts the slots with the clock last and `leave` stops them in reverse.  [changed: PROFILING 29 Nov: aligned]
3. MAY IMPORT: no Ryo crate and no outside crate (Tastemaker `measure-is-pure`). Dev: divan, the crate itself with `fixtures`.
4. TESTS (tests.tsv, 15 rows, all new [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: + `ticking_run_counters_counts_per_thread`; was 14] [changed: RECHECK 29 Nov: I3: + `all_off_passes_the_tool_contract`; was 12] [changed: RECHECK-SHARED 29 Nov: O3: + `counting_allocator_counts_direct_calls`; was 13]): every Off zero-sized and silent; the kit's order; each `with_<tool>` replaces one slot;
   `RecordingCounts` records and counts; the contract checks fail where they must; the counting allocator counts; the listing; the
   Tastemaker rules.  [changed: PROFILING 29 Nov: aligned]
5. PERF TO HOLD: it must cost nothing in the product. Gate cells: G1 instructions in every crate no more than +0.2% against build 139
   with `AllOff` composed (fastapi, dagster, hono, ripgrep, root); G4 0 real-tool symbols in the four gate images and the release `ryo`.
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); every gate image composes `AllOff`.  [changed: RECHECK 29 Nov: F4: the bar-cell rule stated] [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [was: `ryo_scheduler::GateKit`]
   EXPECTED IMPROVEMENTS: none (gate-outcome.md: it must not cost).
6. TASTEMAKER: crate-measure, domain-measure, internal-package-allowlist (allowed-packages = []); the workspace rules measure-is-pure and
   every-tool-has-off (tm-entries.md section 10); test-only-features gains idiomatic-sh-ryo-measure/fixtures.
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-measure --features fixtures -sss > /tmp/ryo_measure.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_measure /tmp/ryo_measure.api   prints nothing
   cargo test -p idiomatic-sh-ryo-measure --features fixtures   passes: the 15 rows of tests.tsv, none ignored [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: RECHECK-SHARED 29 Nov: was 13]  [changed: RECHECK 29 Nov: I3, I4: 13 rows, the result after the command]
   cargo tree -p idiomatic-sh-ryo-measure --edges normal --depth 1 | grep -c -v '^idiomatic-sh-ryo-measure'    prints 0 (no dependency at all)
   tm check crates/ryo    passes crate-measure, domain-measure, measure-is-pure, every-tool-has-off with no new violation
   nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust "$OUTDIR"/ryo | grep -cE 'profile_tools|ryo_profile|ThreadCpuClock|RecordingCounts|CountingAllocator'   prints 0 (G4 and G5 [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: zero real-tool symbols]; OUTDIR is the image directory of `one-engine/scripts/build.sh REV OUTDIR`, gate-nocopy.md:26)  [changed: RECHECK 29 Nov: N54: + the release `ryo`, as G5 lists it]
   for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints every `CRATE <lib>` line within +0.2% of build 139 (G1 with `AllOff` composed [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]) and no BREACH line (run by the integrator)  [new: RECHECK 29 Nov: N12, N54: the G1 command this crate's whole purpose rests on]
8. DO NOT: add a dependency of any kind; put a real tool (a clock, a profiler client) in this crate outside `fixtures`; give an Off a
   field or a body; add an `Option` to `leave`; add a feature other than `fixtures`; make `Instruments` object-safe for `dyn`.
9. PROFILE (profiling.md; REVIEW-CHECKLIST.md N)
   TAKES INSTRUMENTS: none: this crate defines the kit; it has no service that does measured work.
   POINTS: none.
   NOT MEASURED AT A POINT: none.
   SWAPPABLE PARTS: none.
   OWNS: none.
   BENCH: benches/performance.rs (divan, harness = false): bare_probe, all_off_probe, all_off_outcome, all_off_lines, recording_probe [changed: RECHECK 29 Nov: N36: + `outcome`, `lines`] at N and 4N, printing ns-per-element,
          ns-per-element-4n, growth-percent; all_off_probe must equal bare_probe.
   DONE WHEN:
   cargo bench -p idiomatic-sh-ryo-measure --bench performance -- --sample-count 3   exits 0 and prints the three growth measures
   benchmark-collector profile crate:ryo_measure --by-crate --observers all --out /tmp/ryo_measure-profile   exits 0 and writes /tmp/ryo_measure-profile/by-crate.json  [new: RECHECK 29 Nov: N1, N2, N6-N29, N59: the crate's own profile, as every crate's]
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/measure && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_measure-profile --crate ryo_measure   prints nothing  [changed: RECHECK 29 Nov: + `outputs` over the crate's profile]

DECIDED: DECISIONS.md 24.1, accepted 29 Nov (owner: "B"): the tools are injected through every measuring service's `new`
DECIDED: DECISIONS.md 24.2, accepted 29 Nov (owner: "we should have a data structure which holds all of our tools and we inject that"): one kit
```
