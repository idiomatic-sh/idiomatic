DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): compose `globs` as `Arc::new(ryo_lint::outbound::path_globs::factory::globset())` (was lint's `path_globs(..)` over corpus' `globset()`).
# edges/cli: the work order (bead ryo-fmx3.1.13.23.4.111)

Owner, 29 Nov, on describe: "crate? delete both." (bead ryo-fmx3.1.13.23.4.131). `ryo operator list|describe` and
`ryo relation list|describe` go with their benches and tests; inbound/describe is not built. Counts recounted below.

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/edges/idiomatic-sh-ryo
1. MOVE (moves.tsv, 278 rows covering all 188 files of the tip's crates/ryo/cli: 127 path-only, 24 signature, 23 rewritten, 2 restored-main, 102 left-behind; the 26 rows of src/resources/{operator,relation}/** are left behind, dropped: "crate? delete both."; command_tree/surface.txt and tests/replay/sdk.rs lose the four commands and the SDK catalog walk)
   2a207464c  crates/ryo/cli/{LICENSE,README.md,src/main.rs,output.rs,pager,timings/phases,resource module files,tests/**, the 46 frozen answers}  -> crates/ryo/crates/edges/idiomatic-sh-ryo/<same>   path-only
   2a207464c  src/{lib,edge,resources,outcome,outcome/remedy,output/{dry_run,progress},timings,cases}.rs, command.rs files, replay base.rs and languages.rs  -> same place   signature (types to their owners; SURFACE: 3 public lines)
   2a207464c  Cargo.toml, build.rs, src/languages.rs, every composition.rs, query/run/command.rs, output/schemas.rs  -> same place   rewritten (compose at this edge; one language list)
   2a207464c  core/src/outbound/row_sink/{interface,types,errors,factory,adapters/**}.rs  -> src/output/schemas.rs   rewritten (private code); its 4 tests -> src/output/schemas_test.rs
   f4ae3bd802 src/resources/query/run/composition.rs (main's shape on the new crates), tests/smoke.rs  -> same place   restored-main
   LEFT BEHIND src/resources/{operator,relation}.rs and src/resources/{operator,relation}/** (dropped: "crate? delete both."); benches/performance/** (20 files, among them performance/{operator,relation}/** whose fate is also the owner's "crate? delete both."; main deleted the commands bench, cli spec 0.13.0); src/resources/query/run/rendering.rs; row_sink fixtures; main's tests/call_count.rs, replay/counting.rs and tests/fixtures/feature_contracts/** (44)
2. BUILD TO api.txt (3 public lines: resources, resources::command, resources::run; 100 listed private under SURFACE, each pub(crate), since 27 operator and relation lines were dropped 29 Nov). The built crate's generated listing must equal it.
3. MAY IMPORT: idiomatic-sh-ryo-lint, -validate, -language, -corpus, -cache, -scheduler, -store, -programs, -ryoql, -plan, -operators, -screen, -execute, -project, -relations, -table, and the nine languages (css, go, html, json, markdown, python, rust, toml, typescript) each optional behind its feature. Outside: the tip's, unchanged (anstream, clap, indicatif, serde, serde_json, tracing, tracing-chrome, tracing-subscriber, thiserror; tikv-jemallocator under its target cfg). Dev: idiomatic-sh-ryo-sdk (replay suite only). Never the SDK as a normal dependency.
4. TESTS (tests.tsv, 165 rows; recounted 29 Nov: 118 carried, 29 restated, 4 new, 14 dropped: the operator and relation command and schema tests and the two describe remedy tests, "crate? delete both."; the first count was): 130 carried (unit tests of outcome, output, timings, operator and relation commands; command_line 7, command_tree 11, readme 1; 59 replay tests; main's 3 smoke tests), 31 restated (remedy 8, query run 5 + 3 with the 45 frozen answers byte for byte, query validate 4, languages 2, the two list counts, replay languages and spans, the row sink's 4), 4 new (no SDK type in query run, one scheduler, Unrunnable worded by validate, one crossing per command). No allocation test: nothing here runs per file (sheet 9).
5. PERF TO HOLD (perf-gains.tsv rows 37, 52): the binary keeps the jemalloc #[global_allocator] (main.rs:22, replay main.rs:34); query run composes cache discard(), so nothing waits on teardown; one Stores::new() and one rayon pool per process.
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139 re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: start-up for Python, TypeScript and Rust (window-nine.sh) at build 139 or better beyond noise (build 139 Python 317.9 ms, gates.tsv:3; TypeScript and Rust never measured at build 139: nf139 takes them first); the 45 frozen answers byte-identical; G1 `ryo_cli::` instructions +0.2%; G4 no test-only symbol in the release image. EXPECTED IMPROVEMENTS: none of its own (gate-outcome.md).
6. TASTEMAKER (tm-entries.md, edges/cli): cli-crate, the `idiomatic.arch/cli` spec on crates/edges/idiomatic-sh-ryo, internal-package-allowlist (the crates of 3 and the nine languages; never the SDK), the build-script template on build.rs; edges-apart and distribution-wiring re-pointed to the new folder.
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo -sss > /tmp/ryo_cli.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_cli /tmp/ryo_cli.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo --all-features   passes the tests of tests.tsv that run by default (162 less the 14 dropped), by name
   cargo test -p idiomatic-sh-ryo --test smoke   passes main's 3 smoke tests against the installed binary (test = false: run when named)
   cargo tree -p idiomatic-sh-ryo -e normal --depth 1 --prefix none | grep -c idiomatic-sh-ryo-sdk   prints 0
   (cd crates/ryo && ../../target/release/tm check)   exits 0 with no finding under crates/edges/idiomatic-sh-ryo (edges-apart, cli, command, allowlist)
   git grep -nE 'ryo_sdk|ryo_core|ryo_values|linked_sdk|linked_connections|RowSinkPort' -- crates/ryo/crates/edges/idiomatic-sh-ryo/src   prints nothing
   git diff --no-index --exit-code <(git show 2a207464c:crates/ryo/cli/src/resources/query/run/command_test/frozen/index.txt) crates/ryo/crates/edges/idiomatic-sh-ryo/src/resources/query/run/command_test/frozen/index.txt   exits 0
8. DO NOT: depend on the SDK outside [dev-dependencies]; shape query run's table here (lint's rows answers it); keep a second language list; make an item public beyond api.txt; restore the commands bench; skip or ignore a test.
DECIDED: DECISIONS.md 21.1, accepted 29 Nov (owner: accept all picks for now): the command line composes query run itself, as the released version did
DECIDED: DECISIONS.md 21.3, accepted 29 Nov (owner: accept all picks for now): keep the surface the cli spec writes, as api.txt lists it (the sheet's own pick; the decision had no bold pick); cut no new idiomatic.arch/cli version in this build
DECIDED: DECISIONS.md 21.4, accepted 29 Nov (owner: accept all picks for now): one language list
DECIDED: DECISIONS.md 21.6, accepted 29 Nov (owner: accept all picks for now): LintError stays #[non_exhaustive]; one catch-all arm in remedy.rs
```

$CONTRACTS = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. Decisions 2 (lint's rows answers the table, review B8) and 5 (the replay suite stays here, made 28 Nov) are settled. Moves and tests are written to the recommendations.
