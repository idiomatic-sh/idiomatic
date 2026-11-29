DRAFT (28 Nov): final when the owner agrees the sheet
# inbound/lint: the work order (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/inbound/idiomatic-sh-ryo-lint
1. MOVE (moves.tsv, 237 rows: 73 path-only, 7 signature, 85 rewritten (65 new files), 39 restored-main, 33 left-behind)
   2a207464c  crates/ryo/crates/sdk/src/resources/linter/lint/session/{entry,sdk_request,modules,measure}.rs, session.rs, rows.rs, walk.rs:116-124  -> src/inbound/use_cases/lint/{use_case,service}.rs   rewritten (sheet 5b steps 1-9; no SESSIONS, no Batch, no on_owner, no validate call)
   2a207464c  .../lint/types.rs (request and report), errors.rs; sdk query/run/types.rs; core lint/interface.rs  -> lint/{types,errors,interface}.rs   signature (5d)
   2a207464c  executor check_session/report_slots.rs, worker.rs:28-53,108-133, check_session.rs:231-245,726-839  -> lint/service.rs   rewritten (ordinals, sharding, grouping by identity)
   2a207464c  core/src/outbound/memory/**  -> src/outbound/memory/**   path-only; f4ae3bd802 memory fixtures/fake.rs, fake_test.rs   restored-main
   f4ae3bd802 core lint use_case_test{.rs,/**}, fixtures/**, acceptance.{feature,rs}, open/{use_case,use_case_test,acceptance}, tests/allocation.rs  -> lint/** and tests/allocation.rs   restored-main, restated against the new ports
   new        Cargo.toml, src/lib.rs, module files, service_test.rs, src/outbound/{load,screens,population,cache,corpus,path_globs}/{interface,factory,adapters/<callee>/adapter,adapter_test,fixtures/fake,fixtures/contract}.rs
   LEFT BEHIND sdk lint composition.rs, entry.rs, executor.rs, connections.rs, schemas.rs, types.rs:21-51,72-85,129-167 (edges/sdk, plan, corpus); session/call_cache.rs (decision 3); entry.rs:1-36 SESSIONS (decision 4); walk.rs:1-115, walk_test.rs (corpus)
   LEFT BEHIND core lint types.rs, errors.rs (dead family), coordinates.rs (domain/tree moves it: `ryo_tree::Locate`); core row_sink/** (edges/cli); main open interface/types/errors (folded); main lint use_case.rs, service.rs; project_budget tests (project); executor replay/batch.rs (no Batch), worker.rs:194 (execute)
2. BUILD TO api.txt (145 pub/impl lines above NO LONGER PUBLIC, as the Surface note counts: 97 USE CASES, 28 PORTS, 20 FACTORIES [changed: CONSIST 28 Nov: was 144, a miscount]). The built crate's generated listing must equal it. LintUseCaseImpl<E: LintEnv> with LintPorts (5j form B); every other collaborator an Arc<dyn ..Port>.
3. MAY IMPORT: idiomatic-sh-ryo-table, -tree (`Place`, `Line`, `LineColumn`, re-exported; CONSIST 28 Nov), -symbols, -relations, -operators, -ryoql, -plan, -programs, -screen, -execute, -project, -language, -corpus, -cache, -scheduler. Outside: sysinfo, thiserror, tracing. Dev: the same with feature `fixtures` (and `crossings` on the store's fixtures through execute's), cucumber, cargo_metadata. Never validate, describe, the store crate, a language or an edge.
4. TESTS (tests.tsv, 192 rows; 140 in this crate): 109 restated (main's 94 case rows by group, 4 lint scenarios, open's 5 rows and 2 scenarios, the contract's check, the allocation test's 2 rows, the tip's entry and session tests), 54 carried (the memory port's rows, and 42 SDK lint tests plus the 45 frozen query-run answers owned by edges/sdk and edges/cli), 27 new (rows 6, 14, 19, 52, 54 seam tests, nested jobs (B5), Send + Sync, host rows, NOCOPY allocation and crossing counters, 12 port-contract runs). 6 project_budget rows and the walk test move to project and corpus.
5. PERF TO HOLD (sheet 7; perf-gains.tsv rows 6, 10, 17 name lint; 2, 13, 14, 19, 50, 51, 52, 53, 54 it keeps working):
   one load per call (row 6), keys only when the cache keeps (row 10), one result per request in order (row 17), a full hit answered before load (row 14), one screen per language per call (row 19), one &Programs for every worker (row 13), one read per file version inside the job (rows 50, 51), keep before return (row 52), stores opened with min(workers, shards) (row 54).
   Gate cells: G1 `ryo_lint::` instructions no more than +0.2% of build 139's mapped functions (sdk lint session + executor ranges, crate-map.tsv) on fastapi, dagster, hono, ripgrep, root; G2 peak +0.5% on the nine benches; G3 allocator calls +0.5%; Django warm rerun no more than 69.1 ms and one edit no more than 2,481 ms CPU, one worker (decision 6); Tastemaker check CPU and wall at one and ten workers no more than +0.5% of build 139 (decision 3, row 10); dagster retained findings no larger than 58,324,039 bytes (row 18).
6. TASTEMAKER (tm-entries.md, inbound/lint): crate-lint, nu-hex-lint, internal-package-allowlist on crates/inbound/idiomatic-sh-ryo-lint/Cargo.toml (the 14 crates of 3), the `idiomatic.arch/pipeline` spec on src/inbound/use_cases/lint; and the restored lint-allocation-test entry re-pointed at crates/inbound/idiomatic-sh-ryo-lint/tests/allocation.rs.
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-lint -sss > /tmp/ryo_lint.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_lint /tmp/ryo_lint.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-lint --features fixtures   passes the 140 tests of tests.tsv whose destination is in this crate, by name
   cargo test -p idiomatic-sh-ryo-sdk --test lint --test lint_cache --test lint_host --test lint_parse --test lint_provider --test lint_refusals --test lint_unadvertised --test lint_unread   passes the 42 (with the edges/sdk build)
   cargo tree -p idiomatic-sh-ryo-lint -e normal --depth 1 --prefix none   lists exactly the 14 crates of 3, sysinfo, thiserror, tracing
   (cd crates/ryo && ../../target/release/tm check)   exits 0 with no finding under crates/inbound/idiomatic-sh-ryo-lint
   git grep -nE 'thread_local|RefCell<HashMap|on_owner|completed_calls|ryo_executor|ryo_core|ryo_values' -- crates/ryo/crates/inbound/idiomatic-sh-ryo-lint/src   prints nothing
   bash $EVIDENCE/build/ports/landing/landing-gate.sh HEAD <tree> <images>   steps 1-5 PASS (findings identical, three scores, timing pairs, package tests)
   python3 $EVIDENCE/build/tm-int/scripts/window-warm.py   Django warm rerun <= 69.1 ms and one edit <= 2,481 ms CPU against build 139 in the same window (stub-compile.md section 4)
8. DO NOT: add a public item or a file not on the sheet; keep a thread-local session, a whole-call memo or a second admission; call validate or the store crate; take a store or factory as a method argument; dyn a per-file or per-cell collaborator; remove a contract; skip or ignore a test.
BLOCKED ON OWNER: DECISIONS.md 17.1 (one definition per request word, in its owner; RuleId gains the SDK's non-blank check)
BLOCKED ON OWNER: DECISIONS.md 17.2 (a second call `rows` answering the finished query-run table, memory handed to it alone)
BLOCKED ON OWNER: DECISIONS.md 17.4 (what one call keeps for the next: kept answers in the cache; last Programs, Screens and glob matchers behind a short private lock)
BLOCKED ON OWNER: DECISIONS.md 17.5 (OpenUseCase folded into lint; RowSinkPort to the command line; FindingCoordinates to domain/tree, concept `locate/`, CONSIST 28 Nov)
```

$CONTRACTS = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; $EVIDENCE = /workspaces/ryo-poc-evidence/next. Decisions 3 (memo dropped), 6 (the warm cells are gate lines) and 7 (generic ports, form B) are settled. Moves and tests are written to the recommendations.
