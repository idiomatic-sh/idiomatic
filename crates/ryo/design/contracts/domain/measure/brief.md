```
BEAD: ryo-fmx3.1.13.23.5.3            WORKTREE: /workspaces/ryo-build/measure   [changed: HANDOFF 29 Nov: was BEAD ryo-fmx3.1.13.23.4.166.22 (the drafting bead), WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-measure
SHEET: build/ports/stage2/contracts/domain/measure/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 18 rows, all new; no build 139 file moves here: the dormant ledger is left behind by domain/operators, O2) [changed: SIMPLER 29 Nov: owner "simplify it"]: 32 rows of the per-tool design removed (src/instruments/kit.rs, src/instruments/kit/value.rs, src/instruments/kit/value_test.rs, src/clock.rs, src/clock/interface.rs, src/clock/service.rs, src/allocations/interface.rs, src/allocations/service.rs, src/counts.rs, src/counts/interface.rs, src/counts/service.rs, src/trace.rs, src/trace/interface.rs, src/trace/service.rs, src/instructions.rs, src/instructions/interface.rs, src/instructions/service.rs, src/samples.rs, src/samples/interface.rs, src/samples/service.rs, src/heap.rs, src/heap/interface.rs, src/heap/service.rs, src/hardware.rs, src/hardware/interface.rs, src/hardware/service.rs, src/run_counters.rs, src/run_counters/interface.rs, src/run_counters/service.rs, src/run_counters/types.rs, src/fixtures/ticking_run_counters.rs, src/fixtures/ticking_run_counters/service.rs)
   -          new                                                      -> Cargo.toml, src/lib.rs, src/instruments{.rs, /interface.rs, /service.rs, /service_test.rs, /types.rs}
   -          new                                                      -> src/allocations{.rs, /types.rs, /counting_allocator.rs, /counting_allocator/value.rs, /counting_allocator/value_test.rs}
   -          new                                                      -> src/fixtures{.rs, /recording_instruments.rs, /recording_instruments/{service.rs, service_test.rs, types.rs}, /contract.rs}, benches/performance.rs
2. BUILD TO api.txt (84 public lines above NO LONGER PUBLIC, counted by script: 36 USE CASES, 0 PORTS, 48 FACTORIES; every line new: [changed: HANDOFF 29 Nov: recounted after SIMPLER 29 Nov / trial FIX 1 (trial-sweep.md P5)] the trait `Instruments` (`Start`, `enter`, `leave`, `outcome`), `PointName`, `RowsIn`, `RowsOut`,
   `OutcomeName`, `Unmeasured`, `InstrumentsOff`, the std-only `CountingAllocator` with its counts, and behind `fixtures`
   `RecordingInstruments`, its recorded events and the two contract checks). The built crate's generated listing must equal it.
   `InstrumentsOff` is a unit struct; `enter`, `leave`, `outcome` are `#[inline]` and empty. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]: the nine tool traits, their
   Offs, `Kit`, `KitStart`, `AllOff`, the `with_<tool>` builders, the per-tool getters, `lines`/`MeterLines` (ryo_profile's now),
   `ThreadCpu`, `RecordingKit` and `TickingRunCounters` are removed (api.txt NO LONGER PUBLIC); every real tool is a ryo_profile adapter.
3. MAY IMPORT: no Ryo crate and no outside crate (Tastemaker `measure-is-pure`). Dev: divan, the crate itself with `fixtures`.
4. TESTS (tests.tsv, 10 rows, all new): `InstrumentsOff` is zero-sized and passes `tool_contract`; `RecordingInstruments` records
   and counts; the contract checks fail where they must; the counting allocator counts; the listing; the Tastemaker rules. [changed: SIMPLER 29 Nov: owner "simplify it"]
5. PERF TO HOLD: it must cost nothing in the product. Gate cells: G1 instructions in every crate no more than +0.2% against build 139
   with `InstrumentsOff` composed (fastapi, dagster, hono, ripgrep, root); G4 0 real-tool symbols in the four gate images and the release `ryo`. [changed: SIMPLER 29 Nov: owner "simplify it"]
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); every gate image composes `InstrumentsOff`.  [changed: RECHECK 29 Nov: F4: the bar-cell rule stated] [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [was: `ryo_scheduler::GateKit`] [changed: SIMPLER 29 Nov: owner "simplify it"]
   EXPECTED IMPROVEMENTS: none (gate-outcome.md: it must not cost).
6. TASTEMAKER: crate-measure, domain-measure, internal-package-allowlist (allowed-packages = []); the workspace rule measure-is-pure
   (tm-entries.md section 10; `every-tool-has-off` is retired, SIMPLER 29 Nov: one Off for the one trait) [changed: SCOPE-R1 29 Nov: note 5]; test-only-features gains idiomatic-sh-ryo-measure/fixtures. [changed: SIMPLER 29 Nov: owner "simplify it"]
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-measure --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-measure --features fixtures -sss > /tmp/ryo_measure.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_measure /tmp/ryo_measure.api   prints nothing
      cargo test -p idiomatic-sh-ryo-measure --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo test -p idiomatic-sh-ryo-measure --features fixtures   passes: the 10 rows of tests.tsv, none ignored [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: RECHECK-SHARED 29 Nov: was 13]  [changed: RECHECK 29 Nov: I3, I4: 13 rows, the result after the command]
      cargo tree -p idiomatic-sh-ryo-measure --edges normal --depth 1 | grep -c -v '^idiomatic-sh-ryo-measure'    prints 0 (no dependency at all)
      tm check crates/ryo    passes crate-measure, domain-measure, measure-is-pure with no new violation [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: SCOPE-R1 29 Nov: note 5: `every-tool-has-off` dropped from this line: the rule is retired (one Off for the one trait), so no check runs it]
      nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust "$OUTDIR"/ryo | grep -cE 'profile_tools|ryo_profile|RunCounterInstruments|RecordingInstruments|CountingAllocator'   prints 0 (G4 and G5 [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: zero real-tool symbols]; OUTDIR is the image directory of `one-engine/scripts/build.sh REV OUTDIR`, gate-nocopy.md:26)  [changed: RECHECK 29 Nov: N54: + the release `ryo`, as G5 lists it] [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints every `CRATE <lib>` line within +0.2% of build 139 (G1 with `InstrumentsOff` composed [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]) and no BREACH line (run by the integrator)  [new: RECHECK 29 Nov: N12, N54: the G1 command this crate's whole purpose rests on] [changed: SIMPLER 29 Nov: owner "simplify it"]
8. DO NOT: add a dependency of any kind; put a real tool (a clock, a profiler client) in this crate outside `fixtures`; give an Off a
   field or a body; add a second trait, a tool type or a kit; add an `Option` to `leave`; add a feature other than `fixtures`; make `Instruments` object-safe for `dyn`.
9. PROFILE (profiling.md; REVIEW-CHECKLIST.md N)
   TAKES INSTRUMENTS: none: this crate defines the trait and its Off; it has no service that does measured work. [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: none.
   NOT MEASURED AT A POINT: none.
   SWAPPABLE PARTS: none.
   OWNS: none.
   BENCH: benches/performance.rs (divan, harness = false): bare_probe, off_probe, off_outcome, recording_probe [changed: SIMPLER 29 Nov: owner "simplify it"] [was: bare_probe, all_off_probe, all_off_outcome, all_off_lines, recording_probe] [changed: RECHECK 29 Nov: N36: + `outcome`, `lines`] at N and 4N, printing ns-per-element,
          ns-per-element-4n, growth-percent; off_probe must equal bare_probe.
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-measure --bench performance -- --sample-count 3   exits 0 and prints the three growth measures
   benchmark-collector profile crate:ryo_measure --by-crate --observers all --out /tmp/ryo_measure-profile   exits 0 and writes /tmp/ryo_measure-profile/by-crate.json  [new: RECHECK 29 Nov: N1, N2, N6-N29, N59: the crate's own profile, as every crate's]
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/measure && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_measure-profile --crate ryo_measure   prints nothing  [changed: RECHECK 29 Nov: + `outputs` over the crate's profile]

DECIDED: DECISIONS.md 24.1, accepted 29 Nov (owner: "B"): the tools are injected through every measuring service's `new`
DECIDED: DECISIONS.md 24.2, accepted 29 Nov (owner: "we should have a data structure which holds all of our tools and we inject that"): one kit [changed: SIMPLER 29 Nov: owner "yes you've amde it too comoplex simplify it": the injected thing is one adapter of one trait, no nine-slot kit; ADAPTERS 29 Nov: owner "the \"feature flags\" should be different adapters passed in"]
```
