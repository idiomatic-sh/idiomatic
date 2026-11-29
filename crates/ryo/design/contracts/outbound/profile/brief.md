```
BEAD: ryo-fmx3.1.13.23.4.166            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-profile
SHEET: build/ports/stage2/contracts/outbound/profile/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 23 rows, all new: the eight adapters and the metered kit drafted in tools/profile_tools (benchmarks), and
   `ThreadCpuClock` drafted in outbound/scheduler; no build 139 file moves here)
   -          new                                                      -> Cargo.toml, src/lib.rs
   -          new                                                      -> src/<tool>{.rs, /service.rs} for clock, allocations, counts, trace, instructions, samples, heap_snapshot, hardware, run_counters
   -          new                                                      -> src/instruments{.rs, /types.rs, /service.rs}
2. BUILD TO api.txt (every line new: nine adapters with their `impl <Tool>` and `Start = Unmeasured`, `MeteredKit`, `metered()`,
   one factory per adapter). The crate's generated listing must equal it.
3. MAY IMPORT: measure (idiomatic-sh-ryo-measure). Outside: cpu-time, tracing, tikv-jemalloc-ctl, the Callgrind client
   requests, perf_event_open, each in its adapter only. Dev: idiomatic-sh-ryo-measure with features ["fixtures"]. No feature.
4. TESTS (tests.tsv, 11 rows, all new): each adapter passes `tool_contract`; the hardware kind records `unsupported` where the
   PMU refuses; `ThreadCpuClock` reads a growing thread CPU; `metered()` reads only the listed tools.
5. PERF TO HOLD: it costs the product nothing because no default build links it. Gate: G5 (0 real-tool symbols in `tm`,
   `vec`, `vec_ts`, `vec_rust` and the default `ryo`); G6 (an install with cargo's defaults leaves the command line's `profile`
   feature off, so this crate is not built).
   EXPECTED IMPROVEMENTS: none.
6. TASTEMAKER: crate-profile, outbound-profile, internal-package-allowlist (allowed-packages = ["idiomatic-sh-ryo-measure"]);
   instruments-composed-at-edge (this crate is where real tools are defined; nothing in a default build names it);
   no-local-timing (client-at-adapter: outside clocks only in an adapter here).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-profile -sss > /tmp/ryo_profile.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_profile /tmp/ryo_profile.api /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/outbound/profile/api.txt   prints nothing
   cargo test -p idiomatic-sh-ryo-profile   passes: the 11 rows of tests.tsv, none ignored
   cargo tree -p idiomatic-sh-ryo-profile --edges normal --depth 1 | grep -c 'idiomatic-sh-ryo-' | grep -qx 1   exits 0 (measure is the one Ryo dependency)
   cargo tree -p idiomatic-sh-ryo --edges normal --prefix none | grep -c idiomatic-sh-ryo-profile   prints 0 (the default command line does not build it; G6)
   nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust "$OUTDIR"/ryo | grep -cE 'ryo_profile|idiomatic_sh_ryo_profile|profile_tools|ThreadCpuClock|RecordingCounts'   prints 0 (G5)
   tm check crates/ryo    passes crate-profile, outbound-profile, instruments-composed-at-edge, no-local-timing with no new violation
8. DO NOT: depend on any Ryo crate but measure; add a feature; add a point or take a kit; let an engine crate, the SDK or a
   default build depend on it; publish an adapter without its `tool_contract` test; put the out-of-process observer runner here.
9. PROFILE (profiling.md; REVIEW-CHECKLIST.md N)
   TAKES INSTRUMENTS: none: this crate is the kit's real tools; it has no service that does measured work.
   POINTS: none.
   NOT MEASURED AT A POINT: none: a point inside a tool would measure the measuring.
   SWAPPABLE PARTS: none: each adapter is itself what a caller swaps into a slot.
   OWNS: none: the run-level keys stay their owners' (execute, project, scheduler, lint, sdk); `ThreadCpuClock` only reads them in a measuring composition.
   BENCH: none of its own: it exercises only in a measuring composition (the `*_metered` images, `benchmark-collector profile`).
   DONE WHEN:
   cargo test -p idiomatic-sh-ryo-profile   passes the 11 rows of tests.tsv
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/profile   prints nothing

DECIDED: profiling.md O9 (owner, 29 Nov: "wrong", on O8) and O10 (owner, 29 Nov: "they can turn it on if they want sure but the default must not be that")
```
