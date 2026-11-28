DRAFT (28 Nov): final when the owner agrees the sheet
# benchmarks (sheet 22): the work order (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: tools/benchmark (idiomatic-sh-benchmark, binary benchmark-collector); tools/benchmark_contracts; tools/profile_tools;
       crates/ryo/benchmarks/lint_images (ryo-lint-images, own workspace); the linter benches under
       crates/ryo/crates/languages/idiomatic-sh-ryo-{python,rust,typescript}/benchmarks/
1. MOVE (moves.tsv, 1,176 rows: 995 path-only, 144 signature, 29 restored-main, 8 left-behind; data folders of rules, profiles, fragments and results are one `**` row each, every file path-only to the same relative place)
   2a207464c  crates/ryo/crates/benchmark/** (912 files)          -> tools/benchmark/**            path-only; signature where a file names a renamed SDK type or ryo_values (sheet 5e)
   2a207464c  crates/ryo/crates/benchmark/profile_tools/** (4)    -> tools/profile_tools/**        path-only (Cargo.toml signature)
   2a207464c  crates/ryo/crates/benchmark_contracts/** (116)      -> tools/benchmark_contracts/**  path-only / signature (renames)
   2a207464c  crates/ryo/crates/executor/benches/lint_image/** (7), executor/tests/image_sources.rs  -> crates/ryo/benchmarks/lint_images/{**, tests/image_sources.rs}   path-only / signature
   2a207464c  crates/ryo/languages/{python,rust,typescript}/benchmarks/** (linters, benchmark.toml, growth.toml, json_output.rs, patches)  -> crates/ryo/crates/languages/idiomatic-sh-ryo-<lang>/benchmarks/**   path-only; manifests and code with ryo_executor or renames: signature
   2a207464c  crates/ryo/benchmarks/retention/edit_matrix.py      -> same place                    path-only
   f4ae3bd802 benchmark src/inbound/use_cases/profile/** (11), src/outbound/profile_tools/** (15), the three linters' composition/profile.rs   -> tools/benchmark/**, the linter benches   restored-main (decision 4)
   LEFT BEHIND python and go provider benches (languages work order); core/benches corpus and scheduler (their crates); the tm image's capture.rs and images.sh:25 (Tastemaker's work order, decisions 1 and 2)
2. BUILD TO: no api.txt (sheet 5). What a benchmark may name in Ryo is sheet 5 (a)-(c): the SDK's public surface, its bench-hooks print_measurement, the process contracts (vec|vec_ts|vec_rust args, tm check --format sarif, tm --tm-batch, CHECK_SESSION live keys, the ryo::node_counters event). Internal Ryo names reached: tip 8, draft 0. The harness keeps its own surface (37 public traits at the tip, 39 with ProfileUseCase and ProfileToolsPort restored), EnginePort carried unchanged with its implementors.
3. MAY IMPORT: tools/benchmark: idiomatic-sh-benchmark-contracts, idiomatic-sh-ryo-sdk, idiomatic-sh-profile-tools (no ryo_values). tools/benchmark_contracts: idiomatic-sh-ryo-sdk. tools/profile_tools: no Ryo crate. lint_images: idiomatic-sh-ryo-sdk (bench-hooks) and the python, typescript, rust languages. The linter benches: the SDK, their language, benchmark, benchmark_contracts; never ryo_executor or any engine crate.
4. TESTS (tests.tsv, 411 rows): 314 carried (the harness's 291 tests and 48 scenario outlines, benchmark_contracts' 32, the linter benches', image_sources, profile_tools'), 88 restated (renames only, assertions unchanged; the restored profile tests; measure_corpus and the two Ruff `succeeds`, fixed before the build, decision 6), 9 new (the vec process-contract smoke for every CHECK_SESSION key and the node_counters event, the tm-batch byte-equal probe on build 139, the lost Ruff cases, the ProfileToolsPort contract, four planted gate failures G2/G4/G5/G13 in the evidence repository). The 294 frozen Tastemaker cases stay with Tastemaker.
5. PERF TO HOLD: no gain of its own (row 42's clock goes with execute). It holds the measurement of every live row of perf-gains.tsv through unchanged tools (sheet 7): quiet-nine.py (Python, TypeScript, Rust and the check: CPU, peak, ten workers), startup-nine.py, window-warm.py (warm, one edit, store size), CHECK_SESSION counters, price-line-run.py (Callgrind). The bench-hooks clocks are taken where build 139 takes them and no more often, so every bar cell stays comparable (+0.5% window cells, +0.2% instructions).
6. TASTEMAKER (tm-entries.md, benchmarks): in the repository's top-level tastemaker.toml: crate-benchmark, benchmark-collector spec, nu-hex-benchmark, crate-benchmark-contracts, nu-hex-benchmark-contracts, benchmark-doc-page, the two internal-package-allowlist lines (values gone). The restored composition/profile.rs needs the benchmark-linter spec's composition-profile template back: a NEW spec version (0.2.5 is frozen). The Asymptote run templates (bench, bench-timing, profile, test-bench, test-language) become crates/languages/idiomatic-sh-ryo-{lang}/benchmarks/linters/{linter} so every bench lock keeps its key; only path-keyed suppression entries are re-keyed.
7. DONE WHEN:
   PRECONDITION: the gate repair batch of decision 5 has landed (G2, G4, G5, G6, G7, G10, G11, G13 each with its planted failure; build-139 images at /workspaces/ryo-reference-images/2a207464c/; build 139's cells re-taken in a quiet window)
   for m in tools/benchmark tools/benchmark_contracts tools/profile_tools; do cargo test --manifest-path $m/Cargo.toml || exit 1; done   passes the 340 harness, contracts and profile_tools tests of tests.tsv by name, measure_corpus included
   cargo test --manifest-path crates/ryo/benchmarks/lint_images/Cargo.toml   passes image_sources and the two process-contract tests
   cargo test -p idiomatic-sh-ryo-python -p idiomatic-sh-ryo-rust -p idiomatic-sh-ryo-typescript --benches --tests   passes the 17 linter-bench tests, both Ruff `succeeds` included
   git grep -nE 'ryo_executor|ryo_values|request_input|check_session' -- tools crates/ryo/benchmarks crates/ryo/crates/languages/*/benchmarks   prints nothing
   benchmark-collector bench crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff   scores 12,770 cases (and 2,644 Oxlint, 1,015 Clippy for the other two)
   bash $EVIDENCE/build/ports/landing/landing-gate.sh HEAD <tree> <images>   steps 1-5 PASS, the identity receipts equal through the SDK replay
   bash $EVIDENCE/build/codex/lane.sh window bash $EVIDENCE/build/tm-int/scripts/window-nine.sh <tag> "b139=$REFERENCE_IMAGES@2a207464c,new=<images>@<rev>" cold   every cell within +0.5% of build 139
8. DO NOT: name an engine crate from any benchmark; change what a benchmark measures, a process contract's name or meaning, or a CHECK_SESSION key; re-pin a receipt silently; record a failing test as known or skip it; edit a frozen spec version; drop a harness contract.
BLOCKED ON OWNER: benchmarks decision 1 (DECISIONS.md 23.1: the tm image replays each capture as SDK lint calls, --tm-batch flags kept, byte-equal probe on build 139 first)
BLOCKED ON OWNER: benchmarks decision 2 (DECISIONS.md 23.3: the lint images go to crates/ryo/benchmarks/lint_images, own workspace; the alternative is tools/)
BLOCKED ON OWNER: benchmarks decision 3 (DECISIONS.md 23.4: the harness holds the three values strings itself)
BLOCKED ON OWNER: benchmarks decision 4 (DECISIONS.md 23.5: restore ProfileUseCase and ProfileToolsPort, profile_tools the one Linux adapter)
BLOCKED ON OWNER: benchmarks decision 6 (DECISIONS.md 23.6: fix the three failing tests; one whose behaviour is gone is changed by your ruling, never skipped)
BLOCKED ON OWNER: benchmarks decision 7 (DECISIONS.md 23.7: EnginePort carried unchanged in tools/benchmark)
BLOCKED ON OWNER: benchmarks decision 8 (the seven CHECK_SESSION phase clocks keep today's keys and meaning)
```

$EVIDENCE = /workspaces/ryo-poc-evidence/next; $REFERENCE_IMAGES from build/ports/gate-paths.conf. DECISIONS.md 23.2 (receipts rebuilt from the SDK's findings, re-taken once if they cannot match) is made (28 Nov). Decision 5 (gate repair) is a precondition, not a pick. Moves and tests are written to the recommendations.
