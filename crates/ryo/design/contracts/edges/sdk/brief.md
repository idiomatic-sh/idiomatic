DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
# edges/sdk: the work order (bead ryo-fmx3.1.13.23.4.111)

Owner, 29 Nov, on describe: "crate? delete both." (bead ryo-fmx3.1.13.23.4.131). `query::describe`, `operator::{list, describe}`,
`relation::{list, describe}`, the `ryo::operator` and `ryo::relation` resources and their tests go; inbound/describe is
not built. The counts below are recounted after the drop.

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/edges/idiomatic-sh-ryo-sdk
1. MOVE (moves.tsv, 113 rows covering all 153 files of the tip's crates/ryo/crates/sdk: 16 path-only, 9 signature, 13 rewritten (2 new files), 1 restored-main, 74 left-behind; 22 of the left-behind rows are the operator, relation and query describe resources, dropped: "crate? delete both.")
   2a207464c  crates/ryo/crates/sdk/{LICENSE,README.md,src/resources.rs, resource module files, tests/lint*.rs}  -> same place   path-only
   2a207464c  src/resources/linter/lint/{entry.rs:18-97, composition.rs:1-67, types.rs:72-85,129-167, connections.rs}  -> resources/linter/lint/{composition,entry,types}.rs   rewritten (Linter holds Box<dyn LintUseCase>; 5a, 5j)
   2a207464c  src/resources/query/{run,validate}/{entry,composition}.rs, query/run/errors.rs  -> same place   signature / rewritten (query run calls rows; validate's ValidatePorts)
   2a207464c  src/resources/{linter,query,languages}.rs  -> same place   rewritten (re-exports from each type's one definition, 5c)
   LEFT BEHIND src/resources/{operator,relation}.rs and src/resources/{operator,relation}/**, src/resources/query/describe.rs and query/describe/**: dropped: "crate? delete both."
   f4ae3bd802 src/resources/linter/lint/composition_test.rs (8 store_skip cases)  -> same place   restored-main
   new        resources/linter/lint/contract.rs, resources/linter/lint/entry_test.rs
   LEFT BEHIND src/domain/** (SDK copies, decision 1); the lint session, executor link point, rows, walk, schemas, errors (inbound/lint, outbound/corpus, plan); every resource's types.rs, schemas.rs, mirror errors.rs and 9 schemas_test.rs (the mapping, about 700 lines); impl Drop for Linter; From<Arc<rayon::ThreadPool>>; src/cases.rs; benches/performance.rs
   LEFT BEHIND src/resources/languages/** and tests/compile_fail.rs, tests/ui/** (33 files) to outbound/language with the macros
2. BUILD TO api.txt (113 pub/impl lines above NO LONGER PUBLIC since the describe drop of 29 Nov, which moved 39 under it; was 150; as the Surface note counts, all USE CASES [changed: CONSIST 28 Nov: the dropped `From<Arc<ThreadPool>>` line moved under NO LONGER PUBLIC]: 5 own types, 7 free functions, the rest re-exports). The built crate's generated listing must equal it, and crates/edges/idiomatic-sh-ryo-sdk/api.txt is regenerated to the same text.
3. MAY IMPORT: idiomatic-sh-ryo-lint, -validate, -programs, -ryoql, -plan, -operators, -relations, -table, -screen, -execute, -project, -language, -store, -cache, -corpus, -scheduler. Outside: thiserror (and rayon only while decision 2 is unanswered). Never a language, a tool, the command line, symbols, executor, core, execution, matching, values, query_language.
4. TESTS (tests.tsv, 81 rows since 29 Nov: 48 carried, 10 restated, 9 new, 14 dropped: the operator, relation and query describe entry tests and their 7 schema tests, "crate? delete both."; the first count was): 53 carried (the 42 lint integration tests, 9 SDK entry tests, query run's errors mapping, and the trybuild runner owned by outbound/language), 12 restated (validate_contract's 2, the 2 catalog-count entry tests, main's 8 store_skip cases), 9 new (Send + Sync, empty lint, the Rule/Unrunnable wording, row 54 store share, WorkerPool::over, no third method, the lint contract, one crossing per call). No allocation test of its own: the SDK holds no hot code (sheet 7); inbound/lint's allocation test covers the path.
5. PERF TO HOLD (perf-gains.tsv rows naming edges/sdk: 2, 17, 37, 52, 54; and 6, 10, 13 by leaving the SDK): Cache is the only knob, boxed once in new (row 2); lint(Vec) is one call (row 17); no allocator named (row 37); everything kept on disk when lint returns, no Drop doing work (row 52); Stores::new() once, worker(active) per job (row 54); the SDK hashes and admits nothing (rows 6, 10).
   Gate cells: the whole bar table against build 139 (window-nine.sh, +0.5%: total CPU, ten-worker wall, peak, warm rerun, one edit, start-up, store size); the Tastemaker check CPU and wall at one and ten workers +0.5%; G1 `ryo::` (SDK) instructions +0.2% (expected near zero: composition only); G4 no Crossings/CountingStore/CountingAllocator symbol in the tm, vec, vec_ts, vec_rust images.
6. TASTEMAKER (tm-entries.md, edges/sdk): crate-sdk; the `idiomatic.arch/sdk` spec with reexports regenerated from api.txt's `pub use` lines; internal-package-allowlist (the 16 crates of 3; describe dropped); the public-api template on crates/edges/idiomatic-sh-ryo-sdk/api.txt. The sdk-compile-fail, sdk-ui-case, sdk-ui-stderr, sdk-ui-pass entries go with the trybuild cases to outbound/language (sheet 6; tm-entries.md's re-point to the SDK path is superseded).
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-sdk -sss > /tmp/ryo.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo /tmp/ryo.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo public-api -p idiomatic-sh-ryo-sdk -ss | diff - crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/api.txt   prints nothing
   cargo test -p idiomatic-sh-ryo-sdk   passes the 73 tests of tests.tsv whose destination is in this crate, by name
   cargo test -p idiomatic-sh-ryo-sdk --features bench-hooks   passes the same, and ryo::linter::print_measurement exists
   cargo tree -p idiomatic-sh-ryo-sdk -e normal --depth 1 --prefix none   lists exactly the crates of 3
   (cd crates/ryo && ../../target/release/tm check)   exits 0 with no finding under crates/edges/idiomatic-sh-ryo-sdk
   git grep -nE 'ryo_executor|ryo_core|ryo_values|ryo_execution|ryo_matching|ryo_query_language|thread_local|on_owner|impl Drop for Linter|mod schemas' -- crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/src   prints nothing
   bash $EVIDENCE/build/ports/landing/landing-gate.sh HEAD <tree> <images>   PASS (the tm image runs the Tastemaker check through this SDK)
8. TASTEMAKER STAYS PINNED (owner, 29 Nov: "tm explain and tm list can disappear later when we move tm onto the latest ryo release"): Tastemaker stays on its pinned Ryo release; when Tastemaker moves to the new Ryo release, its adapter's relations/relation/operators/operator/grammar calls (crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs at 2a207464c) and `tm explain` / `tm list` are removed then. This work order edits nothing under crates/tastemaker. Open for the PM: the landing gate's tm image (item 7) builds the Tastemaker check against this SDK; with Tastemaker pinned it runs its pinned Ryo, so that image measures the old SDK until Tastemaker moves.
9. DO NOT: define a type a crate below defines (re-export it); hold a session, a walk, a hash or an admission; add a Drop that does work; name an allocator; add a public item or a file not on the sheet; keep a schema mapping; skip or ignore a test.
DECIDED: DECISIONS.md 20.1, accepted 29 Nov (owner: accept all picks for now): re-export the lower crates' types; the mapping goes
DECIDED: DECISIONS.md 20.2, accepted 29 Nov (owner: accept all picks for now): drop From<Arc<rayon::ThreadPool>>, add WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)
DECIDED: DECISIONS.md 20.4, accepted 29 Nov (owner: accept all picks for now): ryo::languages keeps three names; reads and skipped become ryo_language::Languages methods
DECIDED: DECISIONS.md 20.6, accepted 29 Nov (owner: accept all picks for now): the eight table names stay in ryo_table, never SDK copies
DECIDED: DECISIONS.md 20.7, accepted 29 Nov (owner: accept all picks for now): an edge may re-export the types an inbound request or report names
```

$CONTRACTS = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; $EVIDENCE = /workspaces/ryo-poc-evidence/next. Decisions 3 (the corpus factories, review B7) and 5 (constructors live with their types) are settled. Moves and tests are written to the recommendations.
