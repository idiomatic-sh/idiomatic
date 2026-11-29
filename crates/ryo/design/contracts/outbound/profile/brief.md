```
BEAD: ryo-fmx3.1.13.23.5.28            WORKTREE: /workspaces/ryo-build/profile   [changed: HANDOFF 29 Nov: was BEAD ryo-fmx3.1.13.23.4.166 (the drafting bead), WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-profile
SHEET: build/ports/stage2/contracts/outbound/profile/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
DESIGN: SIMPLER 29 Nov (owner: "yes you've amde it too comoplex simplify it") and ADAPTERS 29 Nov (owner: "the "feature flags" should be
   different adapters passed in"): ten adapters of the one trait `ryo_measure::Instruments`, one per tool plus `InstrumentsOn` (every
   tool). What is measured is decided by the adapter an edge passes to `new`. No feature, no runtime tool list. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
1. MOVE (moves.tsv, 26 rows, all new; the adapters' bodies are the ones drafted 29 Nov in tools/profile_tools (benchmarks) and the
   scheduler's `ThreadCpuClock`; no build 139 file moves here)
   -          new                                                      -> Cargo.toml, src/lib.rs
   -          new                                                      -> src/<adapter>{.rs, /service.rs} for clock, allocations, counts, trace, instructions, samples, heap_snapshot, hardware, run_counters, instruments_on
   -          new                                                      -> src/meter{.rs, /types.rs} (`MeterLines`, `MeterLine`)
2. BUILD TO api.txt (52 public lines above NO LONGER PUBLIC, counted by script: 0 USE CASES, 20 PORTS, 32 FACTORIES; every line new: [changed: HANDOFF 29 Nov: recounted after SIMPLER 29 Nov / trial FIX 1 (trial-sweep.md P5)] ten adapters, each `impl Instruments` with `Start = Unmeasured`, `new()` and `lines()`;
   `MeterLines`, `MeterLine`). The crate's generated listing must equal it.
3. MAY IMPORT: measure (idiomatic-sh-ryo-measure). Outside: cpu-time, tracing, tikv-jemalloc-ctl, the Callgrind client
   requests, perf_event_open, each in its adapter only. Dev: idiomatic-sh-ryo-measure with features ["fixtures"]. No feature.
4. TESTS (tests.tsv, 11 rows, all new): each of the ten adapters passes `tool_contract` and its `lines()` parse as METER rows;
   `HardwareInstruments` records `unsupported` where the PMU refuses; `RunCounterInstruments` prints build 139's clock keys
   and `worker_cpu` counts only jobs off the calling thread; `InstrumentsOn` writes every tool's rows.
5. PERF TO HOLD: it costs the product nothing because no default composition passes an adapter of it. Gate: G5 per binary
   (0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`); G6 (the `ryo` binary links no ryo_profile code; the command
   line package's second binary `ryo-profile` does). EXPECTED IMPROVEMENTS: none.
6. TASTEMAKER: crate-profile, outbound-profile, internal-package-allowlist (allowed-packages = ["idiomatic-sh-ryo-measure"]);
   instruments-composed-at-edge (this crate is where real tools are defined; only an edge's binary or a caller of
   `Linter::instrumented` names it); no-local-timing (client-at-adapter: outside clocks only in an adapter here).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-profile --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-profile -sss > /tmp/ryo_profile.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_profile /tmp/ryo_profile.api /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/outbound/profile/api.txt   prints nothing
      cargo test -p idiomatic-sh-ryo-profile --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      cargo metadata --format-version 1 --no-deps --manifest-path crates/ryo/crates/outbound/idiomatic-sh-ryo-profile/Cargo.toml | python3 -c 'import json,sys; print([p["features"] for p in json.load(sys.stdin)["packages"] if p["name"]=="idiomatic-sh-ryo-profile"][0])'   prints {} (no feature)
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo test -p idiomatic-sh-ryo-profile   passes: the 11 rows of tests.tsv, none ignored
      cargo tree -p idiomatic-sh-ryo-profile --edges normal --depth 1 | grep -c 'idiomatic-sh-ryo-' | grep -qx 1   exits 0 (measure is the one Ryo dependency)
      nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust "$OUTDIR"/ryo | grep -cE 'ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOn|ClockInstruments|RunCounterInstruments|RecordingInstruments'   prints 0 (G5, G6)
      tm check crates/ryo    passes crate-profile, outbound-profile, instruments-composed-at-edge, no-local-timing with no new violation
8. DO NOT: depend on any Ryo crate but measure; add a feature or a runtime tool list; add a point or take an adapter; let an
   engine crate, the SDK or the `ryo` binary depend on it; publish an adapter without its `tool_contract` test; put the
   out-of-process observer runner here.
9. PROFILE (profiling.md; REVIEW-CHECKLIST.md N)
   TAKES INSTRUMENTS: none: this crate is the real adapters; it has no service that does measured work.
   POINTS: none.
   NOT MEASURED AT A POINT: none: a point inside a tool would measure the measuring.
   SWAPPABLE PARTS: none: each adapter is itself what an edge passes.
   OWNS: the printing of build 139's clock keys (`RunCounterInstruments`' `CHECK_SESSION clocks` line), read at the owners' points (execute, project, scheduler, lint). [changed: SIMPLER 29 Nov: owner "simplify it"]
   BENCH: none of its own: it exercises only where an edge passes it (the `*_metered` images, the `ryo-profile` binary, `benchmark-collector profile`).
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo test -p idiomatic-sh-ryo-profile   passes the 11 rows of tests.tsv
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/profile   prints nothing

DECIDED: profiling.md O9 (owner, 29 Nov: "wrong", on O8), O10 (owner, 29 Nov: "they can turn it on if they want sure but the default must not be that"), SIMPLER 29 Nov (owner: "yes you've amde it too comoplex simplify it") and ADAPTERS 29 Nov (owner: "the "feature flags" should be different adapters passed in")
```
