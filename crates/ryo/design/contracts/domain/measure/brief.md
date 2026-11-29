```
BEAD: ryo-fmx3.1.13.23.4.166.22            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-measure
SHEET: build/ports/stage2/contracts/domain/measure/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 34 rows: all new; no build 139 file moves here: the dormant ledger is left behind by domain/operators, O2)
   -          new                                                      -> Cargo.toml, src/lib.rs, src/instruments{.rs, /interface.rs, /types.rs}
   -          new                                                      -> src/<tool>{.rs, /interface.rs, /service.rs} for clock, allocations, counts, trace, instructions, samples, heap, hardware
   -          new                                                      -> src/counts/fixtures.rs, src/kit{.rs, /value.rs, /value_test.rs}, benches/performance.rs
2. BUILD TO api.txt (every line new: `Instruments` with its 9 associated types and 11 methods, 5 value types, 8 tool contracts, 8 Offs,
   `Kit`, `KitStart`, `AllOff`, `RecordingCounts` behind `fixtures`). The built crate's generated listing must equal it.
   Every Off is a unit struct; its `start`, `stop` are `#[inline]` and empty and `lines` answers `MeterLines(Vec::new())`.
   `Kit`'s `enter` starts the slots in the listed order and `leave` stops them in reverse.
3. MAY IMPORT: no Ryo crate and no outside crate (Tastemaker `measure-is-pure`). Dev: divan, the crate itself with `fixtures`.
4. TESTS (tests.tsv, 9 rows, all new): every Off zero-sized and silent; `AllOff` zero-sized with no lines; the kit's start and stop
   order; each `with_<tool>` replaces one slot only; `RecordingCounts` records points, order and rows; every tool has an Off and a slot;
   the listing; the Tastemaker rules.
5. PERF TO HOLD: it must cost nothing in the product. Gate cells: G1 instructions in every crate no more than +0.2% against build 139
   with `AllOff` composed (fastapi, dagster, hono, ripgrep, root); G4 0 real-tool symbols in the four gate images and the release `ryo`.
   EXPECTED IMPROVEMENTS: none (gate-outcome.md: it must not cost).
6. TASTEMAKER: crate-measure, domain-measure, internal-package-allowlist (allowed-packages = []); the workspace rules measure-is-pure and
   every-tool-has-off (tm-entries.md section 10); test-only-features gains idiomatic-sh-ryo-measure/fixtures.
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-measure --features fixtures -sss > /tmp/ryo_measure.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_measure /tmp/ryo_measure.api   prints nothing
   cargo test -p idiomatic-sh-ryo-measure --features fixtures        (the 9 rows of tests.tsv pass; none ignored)
   cargo tree -p idiomatic-sh-ryo-measure --edges normal --depth 1 | grep -c -v '^idiomatic-sh-ryo-measure'    prints 0 (no dependency at all)
   tm check crates/ryo    passes crate-measure, domain-measure, measure-is-pure, every-tool-has-off with no new violation
   nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust | grep -cE 'profile_tools|RecordingCounts'   prints 0 (G4; OUTDIR is the image directory of build.sh)
8. DO NOT: add a dependency of any kind; put a real tool (a clock, an allocator counter, a profiler client) in this crate; give an Off a
   field or a body; add an `Option` to `leave`; add a feature other than `fixtures`; make `Instruments` object-safe for `dyn`.
9. PROFILE (profiling.md; REVIEW-CHECKLIST.md N)
   TAKES INSTRUMENTS: none: this crate defines the kit; it has no service that does measured work.
   POINTS: none.
   NOT MEASURED AT A POINT: none.
   SWAPPABLE PARTS: none.
   OWNS: none.
   BENCH: benches/performance.rs (divan, harness = false): all_off/enter_leave at N and 4N points, printing ns-per-element,
          ns-per-element-4n, growth-percent; it must equal an empty bench.
   DONE WHEN:
   cargo bench -p idiomatic-sh-ryo-measure --bench performance -- --sample-count 3   exits 0 and prints the three growth measures
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/measure   prints nothing

DECIDED: DECISIONS.md 24.1, accepted 29 Nov (owner: "B"): the tools are injected through every measuring service's `new`
DECIDED: DECISIONS.md 24.2, accepted 29 Nov (owner: "we should have a data structure which holds all of our tools and we inject that"): one kit
```
