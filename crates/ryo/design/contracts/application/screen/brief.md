DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M14 prepared per worker (decision 3); M15 two calls with execute's fill between (decision 4); M16 `facts` reads a store-table copy made as build 139 copies for the screen. Each is stated in the sheet's decision (its MOVE line) and the listing.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): `prepare_screens` calls `ryo_relations::Description::class_of` to skip engine relations, as executor check_session/pairs.rs:87 (api.txt `# DATAFLOW` CALLS line).
```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-screen   (package idiomatic-sh-ryo-screen, library ryo_screen)
1. MOVE (moves.tsv, 106 rows: 2 path-only, 100 rewritten, 4 left-behind; 6,882 tip lines without tests, every file rewritten
   because the inputs change: typed plan nodes for `FinishStep`, `TreeRead` for `NodeTable`, `TextId` for `run.sym`)
   2a207464c  check_session/pairs.rs:13-167, 427-483, check_session.rs:72-85, 959-974, reader_run/pairs.rs
                                                                -> src/inbound/use_cases/prepare_screens/use_case.rs   rewritten
   2a207464c  first.rs:7-47 (Vocab, Language)                   -> src/inbound/use_cases/prepare_screens/types.rs    rewritten
   2a207464c  check_session/pairs.rs:168-392 (Checks::exclude, asked_first, exact_locations)
                                                                -> src/inbound/use_cases/screen/use_case.rs          rewritten
   2a207464c  pairs.rs:393-426, reader_run.rs:12-42, first.rs:48-50 -> src/domain/screening/service.rs           rewritten
   2a207464c  pair_summary.rs (+ compact, cost, exact:63-1061, groups, paths, patterns, precheck, project, regexes),
              pair_checks.rs:1-171, 377-1330 (+ counts, witness), pair_skip.rs:1-422
                                                                -> fourteen crate-private concepts beside screening (sheet 5x:
                                                                   summarize, atoms, filters, selections, witness_program,
                                                                   optimize + passes, price, projections, predicates, guards,
                                                                   certify, evaluate + domains, witness_run, clauses), each file
                                                                   within 400 lines (file-length), one row per part   rewritten
   2a207464c  pair_summary.rs:41-108, 129-153, exact.rs:1-62    -> src/domain/screening/types.rs                     rewritten
   2a207464c  pair_summary.rs:109-128 (Program), pairs/atoms.rs -> src/domain/screening/screens/value.rs             rewritten
   2a207464c  pair_checks.rs:172-376, pair_skip.rs:423-527      -> src/domain/screening/screen_scratch/value.rs      rewritten
   2a207464c  pair_skip.rs:528-610, pair_checks.rs:1331-1378    -> src/domain/{clauses,evaluate}/service_test.rs     path-only
   LEFT BEHIND check_session.rs:1159-1200, 1280-1311, finish/session.rs:546-572   application/execute (the gate, the calls, publish_locations)
               reader_run/packet.rs, host_columns.rs                               application/execute behind `ScreenFile`; `executable` outbound/corpus
               project.rs:134-158 (witness_columns)                                application/project, rows through execute's `ScreenFile::facts`
               main's presence/types.rs, gating/service.rs, NodeMove::Empty        domain/operators `Gate`; execute; operators `Run::run`
   Private values beyond sheet 5t's list: none. Every private struct with an inherent impl lands in one of the three
   values (`Screens`, `ScreenScratch`, `NodeSet`) or a value of a concept of sheet 5x (`Summary`, `SchedulePlan`,
   `BoundSummary`, `Projection`, `FileSymbols`); the compiler's `Builder` methods are split across `summarize`, `atoms`,
   `filters`, `selections`; enums go to types.rs, literals to constants.rs (PATTERN.md section 2). No file over 400 lines.
2. BUILD TO api.txt (66 public lines: 28 USE CASES, 32 PORTS, 6 FACTORIES; 14 lines listed private, kept private). The
   built crate's generated listing must equal the three sections of api.txt with the tags removed.
3. MAY IMPORT: table, tree, symbols, relations, operators, plan, programs, language (exactly these 8). Outside: regex,
   smallvec, rustc-hash, bumpalo. Dev: idiomatic-sh-ryo-table with features ["fixtures"]. No execute, no project, no
   matching (the compiled glob comes from operators' `PreparedProgram::call`), no execution_domain.
4. TESTS (tests.tsv, 21 rows): 7 carried (4 content-screen, 3 witness), 14 new (screen-forced-Run parity; Answered
   rows equal evaluated rows, decision 9.2 made; NOCOPY in-place read; three `ScreenFile` guards; one word one id;
   `Screens` shared by workers; prepare once per language; witness compiler case table; asked_first fixed; NodeSet;
   scratch reuse; the `ScreenFile` contract cases execute runs). main's gating test goes to execute (decision 9.5).
5. PERF TO HOLD: rows 11, 19, 21, 28, 29, 35, 49 live, and 12, 24 through `ScreenFile` and `asked_first`; room for 13
   (sheet section 7). `prepare_screens` once per language per request set, never per worker; `screen` once per file;
   the port once per relation per file; no `dyn`; fact cells read in place. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells against build 139 in the same run: pairs asked equal to build 139's on every workload (landing-gate.sh step 4;
   row 19 199,111, row 35 Django 111,944, row 28 hono 4,196); parity 412/413 on three and 411/413 on dagster, cases 12,770,
   Oxlint 2,644, Clippy 1,015, Tastemaker 294; G1 exclusive Ir of `ryo_screen::` no more than +0.2% on fastapi, dagster,
   hono, ripgrep, root; G2 peak at build 139 or better beyond noise; G3 allocator calls no more than +0.5%; G4 0 test-only symbols.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): the ten-worker wall cells below build 139 (row 13: screens
   prepared once and shared, never per worker; fastapi requirement_programs 4,120 -> 412 at ten workers, WORKERS-PRICE.md:86).
   The `CHECK_SESSION` names `screen`, `bound_proofs`, `skipped`, `certified` stay (execute times and counts them).
6. TASTEMAKER: crate-screen, nu-hex-screen, the internal-package-allowlist of screen's Cargo.toml (tm-entries.md
   section 2); static-domain-interfaces (5c); no-cell-copies (6a: no `Vec<CellWord>` here), test-only-features (6a);
   crate-layers (screen < execute); no-public-options 0.3.0 (section 4); nu-hex 0.4.0 with concept 0.2.1
   (`domain/screening`).
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-screen -sss > /tmp/ryo_screen.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_screen /tmp/ryo_screen.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo tree -p idiomatic-sh-ryo-screen -e normal --depth 1 --prefix none | sort -u   lists exactly the 8 crates of 3 and regex, smallvec, rustc-hash, bumpalo
   cargo test -p idiomatic-sh-ryo-screen   passes, no test ignored
   cargo test -p idiomatic-sh-ryo-screen -- --list > /tmp/screen-tests.txt; tail -n +3 tests.tsv | cut -f3 | sort -u | while read t; do grep -q "$t: test" /tmp/screen-tests.txt || echo "MISSING $t"; done   prints nothing
   cargo clippy -p idiomatic-sh-ryo-screen --all-targets --all-features -- -D warnings   exits 0
   cargo build -p idiomatic-sh-ryo-screen --features pair-diagnostics   exits 0
   (cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-screen)   exits 0 with the tree-built tm
   git grep -n -E 'RefCell|Rc<|Mutex|Vec<CellWord>|&\[u64\]|NodeTable|run\.sym' -- crates/ryo/crates/application/idiomatic-sh-ryo-screen/src/domain/screening/screens   prints nothing (Screens is Send + Sync, words frozen)
   at the gate: build/ports/landing/landing-gate.sh step 4 pair counts equal build 139's; price-root-split.py with PRICE_BY_CRATE=1 shows ryo_screen:: within +0.2%
8. DO NOT: add a public item or change a line of api.txt; take a dictionary, a store or a `FileFacts` in any call;
   copy a column out of the store; prepare anything per worker or per file; read `host_columns`, `Layout` or a
   language crate; decide rule applicability (execute's); add a verify call after `Verdict`; remove a contract.
DECIDED: DECISIONS.md 9.1, accepted 29 Nov (owner: accept all picks for now): the operator's part of screening read from operators' `Gate`/`StepSummary` and each node's `call`/`inputs`, the language-aware part kept here; built as picked
DECIDED: DECISIONS.md 9.3, accepted 29 Nov (owner: accept all picks for now): one `Screens` per language per request set, shared by every worker; built as picked
DECIDED: DECISIONS.md 9.4, accepted 29 Nov (owner: accept all picks for now): one `screen` call per file, fills through `ScreenFile::facts`; built as picked
DECIDED: DECISIONS.md 9.5, accepted 29 Nov (owner: accept all picks for now): rule applicability stays in execute; built as picked: no applicability here
DECIDED: DECISIONS.md 9.6, accepted 29 Nov (owner: accept all picks for now): same-layer imports when acyclic: execute imports this crate; nothing to build here, the edge is execute's
```
