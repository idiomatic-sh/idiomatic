# outbound/corpus: re-review against REVIEW-CHECKLIST.md (29 Nov 2026)

Bead ryo-fmx3.1.13.23.4.155. Brief: `briefs/rereview.md`. Inputs read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md (M30, M31,
M32, M35), checks/review-prechecks.md, dataflow.md and dataflow.dot (corpus nodes n14 to n17, lint's n108 and n119), leaks.md,
gate-outcome.md, gate-nocopy.md, stub-compile.md, tm-violations.md, tm-entries.md, tm-rules.md, tm-assets/proof/stubs-specs.tsv,
perf-gains.tsv, and this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv and tests.tsv.

**Scripts.** All were run on a scratch copy of the contracts folder, so the derived files they write (coverage.tsv, dataflow.*,
DECISIONS.md, START.md) were not rewritten under the other reviewers. One slip: `coverage.py` was run once against the live folder
and rewrote `coverage.tsv`. The one changed line is `finish/answer.rs` gaining `outbound/store`, which comes from outbound/store's
own edit, not from this crate. No stub workspace and no cargo were run.

Results for corpus:
- Before: check-plain 0, check-types 0, check-quotes 0, check-graph 0, check-di 0, check-files 0, coverage 0 failures,
  tests-coverage 0, leaks 0, dataflow 0, decisions 0, check-ledger 0. check-workorders: 1 (`brief.md:49`).
- After, on the revised files: check-workorders 0, check-files 0, check-plain 0, check-types 0, check-di 0, check-quotes 0,
  tests-coverage 0, leaks 0, decisions 0 (15.7 open). check-plain, check-types, check-quotes, check-di and leaks were also run
  read-only on the live folder; none prints a corpus line. The other crates' lines there come from their own revisions in flight.

**Judged from the last compile, not re-run.** A4, A5, B4, I5 and K3 are judged from two records. The first is the composition
probe in dataflow.md:3: "0 failures; the probe 0 errors, 0 warnings", generated at 04:04, after this crate's last edits at
03:59. The second is stub-compile.md:3-5: a cold check with `-D warnings`, 0 errors and 0 warnings. One change since then is
for the reconcile pass to compile: `check` moved from `ryo_corpus::outbound::corpus::fixtures::contract` to
`ryo_corpus::inbound::use_cases::corpus::fixtures::contract`. No signature changed.

## The table

| check | before | fix (REVIEW 29 Nov) | after |
|---|---|---|---|
| A1 three sections, then NO LONGER PUBLIC | PASS (api.txt `# USE CASES`, `# PORTS`, `# FACTORIES (not a contract)`, `# NO LONGER PUBLIC`) | PORTS is now empty, with a comment saying why | PASS |
| A2 one method per use case; only reachable types public | FAIL. `CorpusUseCase` has five methods, and the contract sat at `src/outbound/corpus/fixtures/contract.rs`, so `use-case-methods` would read it as a plain use case: its query antijoins only `{dir}/{part}/fixtures/contract.rs`. Also, `ExecutablePermission` (5 lines) and `FileBytes` (4 lines), both reached from `Stamp` and `FileVersion`, were listed under FACTORIES | `check` moved beside the use case (api.txt, moves.tsv rows 8, 9, 41, 42, tests.tsv contract rows). The 9 lines moved to USE CASES. The one-use-case-or-five question is decision 7 (sheet 10, summary "Open"), recommending one | PASS under `use-case-methods`; owner question 7 |
| A3 each port declared by its user | PASS: corpus declares no port; lint declares `ryo_lint::CorpusPort` (lint api.txt:162). `check` sat under PORTS but is not a port | `check` listed under USE CASES | PASS |
| A4 implementer has everything public | PASS: the probe compiles 0/0 (dataflow.md:3) | none | PASS (reconcile re-runs) |
| A5 rest private, with reasons | PASS: each NO LONGER PUBLIC line has `--` and a reason; the probe compiles 0/0 | none | PASS |
| A6 one factory per adapter; only edges call factories | PASS: `ignore` for the ignore adapter, `memory` for the memory adapter. dataflow.dot builds edges only from n3, n5 and n13 (sdk `Linter::new`, sdk `query::run`, cli `resources::run`) | none | PASS |
| A7 listing equals api.txt | PASS: listing-diff.py is in DONE WHEN. FAIL on counts: brief section 2 said 71/53/2/16 and the sheet said 44 items; both predate DATAFLOW 29 Nov | brief 2, sheet 5 and 5t now say 52 lines: 47 USE CASES, 0 PORTS, 5 FACTORIES | PASS |
| B1 no Option | PASS (check-plain 0) | none | PASS |
| B2 no bare primitives | PASS (check-plain 0). `SkippedDirectories(pub Vec<Box<str>>)` is a named newtype and the script admits it | none | PASS |
| B3 one definition per concept | PASS (check-types: no corpus line) | none | PASS |
| B4 enums list variants, structs fields | PASS (stub compile) | none | PASS |
| B5 no layout word | PASS: no rows, columns, slots or `Vec<u64>` in a line | none | PASS |
| C1 long-lived deps through `new` | PASS: the factories take root, given files and skips; the adapters hold no service | none | PASS |
| C2 no store in a method | PASS (check-di: no corpus line) | none | PASS |
| C3 methods take only what they act on | PASS: `inventory(listing)`, `read(entry)`, `stat(path)`, `observe_entry(path)`, `observed(into)` | none | PASS |
| C4 injected types generic; Env over three | PASS: no collaborators | none | PASS |
| C5 `dyn` only at crossings | PASS: no `dyn` in the listing | none | PASS |
| C6 only edges name concretes | PASS: adapters `pub(crate)`, factories return `impl CorpusUseCase` | none | PASS |
| C7 fixture in a few lines; a test through fakes | PASS: `CorpusFake` (tests.tsv `fake_test.rs succeeds`, `..unstable`) | none | PASS |
| D1 spec matches namespace | PASS: tm-entries.md:137-139 `crate-corpus`, `nu-hex-corpus`, allowlist | none | PASS |
| D2 primitive file names; 5t list | PASS by script, but the 5t Files list was stale: `outbound/corpus/interface.rs (CorpusPort)`, "the two ports" in lib.rs, `ListedNumber` | 5t Files list rewritten to match moves.tsv | PASS |
| D3 behaviour behind interface.rs, no I/O in domain | PASS: no domain concepts; the use case is in `interface.rs`, and the adapters implement it | none | PASS |
| D4 file length, no catch-all | FAIL (Read). Everything goes into `adapters/ignore/adapter.rs`: the tip's 371 lines, less `listed` (18), `given_date` (7) and the retry loop, plus `with_separator`/`input_path` (22), the memo and `observed` (project.rs:583-628) and `Missing`/`FileOrigin`. That comes to about 414 lines, over the 400-line `file-length` budget, and the work order said nothing | brief 1, moves.tsv 16/27/30/32, sheet 5t: `impl From<&std::fs::Metadata> for Stamp` and `impl From<PlatformPath<'_>> for FilePath` go to `adapters/ignore/types.rs` as trait impls (about 55 lines out) | PASS (about 360) |
| D5 imports; IMPORTS = MAY IMPORT | PASS: check-graph 0; `IMPORTS: language` = `MAY IMPORT: ryo_language` | none | PASS |
| E1 no open tm-violations row | PASS: V13, V26, V41, V63, V64, V67, V75 are all FIXED. Section 3's "missing" row is stale, since tm-entries.md now has both entries | none here (Needs, 4) | PASS |
| E2 entries exist at the new path | PASS: tm-entries.md:137-138 at `crates/outbound/idiomatic-sh-ryo-corpus`. Its description still says "and path globs" | Needs, 1 | PASS (description: Needs) |
| E3 old-path rules re-versioned | PASS: no trunk rule names corpus (sheet 2); `io-at-boundary`'s new version is listed (tm-entries.md:262) | none | PASS |
| E4 new rules drafted | FAIL: tests.tsv relied on `one-place-touches-source-files`, which is drafted nowhere | that row now names nu-hex's existing `io-at-boundary` (tm-rules.md:162); brief 6, sheet 9 and 11 | PASS |
| F1 every live gain names a listing item | FAIL: rows 4 and 10 (perf-gains.tsv lists outbound/corpus on both) had no row in sheet 7 | sheet 7 gains rows 4 (`observe_entry`, lazy, memoised) and 10 (no hash; `FileOrigin::Disk { identity }`) | PASS |
| F2 hot data stays in the store | PASS: no cells; `FileBytes` shares on `Clone` | none | PASS |
| F3 allocation and crossing tests | PASS: `observe_entry_allocates_nothing_per_lookup`, `file_bytes_clone_is_a_handle` | none | PASS |
| F4 PERF TO HOLD: cells, bar rule, G1, improvements | FAIL. The stat gate cell was "on the Tastemaker check at or below 57,985", which is a recorded figure, and gate-outcome.md:14 says the gate never compares against one. It also ran on the `tm` image, which for the new tree is Tastemaker on the pinned old SDK (gate-outcome.md:56-58), so it never calls this crate. The bar rule, G1 +0.2% and "none of its own" were all stated | the stat cell is now fastapi, hono and ripgrep through the new SDK's images, at or below build 139's counts from the same run; the Tastemaker cells stay floor-only | PASS |
| G1 benchmarks build and measure the same | PASS: the divan corpus bench moves in (sheet 8) and uses only listed items (`factory::ignore`/`memory`, `inventory`, `read`) | none (benchmarks' line 345 is stale: Needs, 5) | PASS |
| G2 stderr keys and events | PASS: the gate reads no key from this concept; the `CHECK_SESSION live` keys are lint's | none | PASS |
| H1 "Owns" is one thing | FAIL: the line itself has no "and", but section 1 still argued "the path globs belong here", which DATAFLOW 29 Nov made lint's | section 1 rewritten | PASS |
| H2 each lever changes inside the crate | FAIL (text): sheet 7 claimed "the literal probe and the prefix ranges" land here | they are lint's now; row 51 and row 50's inode half stay | PASS |
| I1 no open choice; DONE WHEN starts with a command | FAIL: `brief.md:49` "gate-nocopy.md G1, G3, G4 lines ... print PASS" | three commands: `price-root-split.py` by crate, `price-malloc-calls.py`, `nm ... | grep -c` | PASS (check-workorders 0) |
| I2 moves cover the concept | PASS (coverage.py 0 failures) | +1 row (`inbound/use_cases/corpus/fixtures.rs`) | PASS |
| I3 tests carried; contract tests per adapter | FAIL. Rows 6, 8, 9 and 11 count a disk adapter's syscalls inside a contract over `&impl CorpusUseCase`, which cannot read a counter. Row 6 left "counting fake / strace-free counter" open. Row 9 counted "read once by the caller's grouping", which is execute's | rows 6, 8 and 11 moved to the ignore adapter's tests, counted by a `#[cfg(test)]` counter field (instance-owned, because `stateless-adapters` refuses a static). Row 9 is now `a_path_has_one_identity_under_two_corpus_values`, and the read-once count goes to execute (Needs, 3). Row 7 proves "without the disk" with a given path that is absent from disk | PASS |
| I4 DONE WHEN runs as written, result stated | FAIL: the strace line was prose ("on the tm image over the Tastemaker check (gate window ...)"); `cargo bench --no-run` gave no result; `cargo test` said 29 rows (there are 24 in-crate rows) | each line is now a runnable command followed by its result | PASS |
| I5 contracts compile together | PASS (stub-compile.md:3-5, dataflow.md:3) | reconcile re-runs after the `check` path move | PASS |
| J1 quotes match | PASS (check-quotes 0) | none | PASS |
| J2 ledger | PASS (check-ledger 0) | none | PASS |
| J3 summary matches the listing | FAIL: PORTS showed "// check"; "`Send`/`Sync` on both traits"; contract and gate rows were out of date; "sheet.md (597 lines) and api.txt (123 lines)" | summary updated, with decision 7 under "Open" | PASS |
| K1 nodes and edges match | PASS: n15 `CorpusUseCase`; n16 and n17 (`ignore`, `memory`) implement it; lint's n119 calls it; the edges build n16 and n17 | none | PASS |
| K2 dataflow.py | PASS (0 failures) | none | PASS |
| K3 probe type-checks | PASS (dataflow.md:3, 0/0) | none | PASS (reconcile re-runs) |
| L1 no language concept | PASS (leaks.py: no corpus line) | none | PASS |
| L2 no rule or linter concept | PASS (leaks.py). Linter names appear only as gate benchmark names in the work order | none | PASS |
| L3 relations and kinds declared by languages | PASS: the crate names no relation or kind | none | PASS |
| L4 benchmark packs not read | PASS: no pack is read; the divan bench builds its own tree | none | PASS |

**Fails before: 12** (A2, A7, D4, E4, F1, F4, H1, H2, I1, I3, I4, J3). **Fails after: 0.** A2 passes under Tastemaker
`use-case-methods`; the checklist's literal "one method" is owner question 7.

## Needs other crates (for the reconcile pass)

1. **tm-entries.md:137.** `crate-corpus` is described as "the files a request covers, and path globs". Drop "and path globs";
   lint's entry holds them since DATAFLOW 29 Nov.
2. **perf-gains.tsv rows 50, 51 and 10.** Rows 50 and 51 name `ryo_corpus::CorpusPort::read`. Since SURFACE 28 Nov that is
   `ryo_corpus::inbound::use_cases::corpus::interface::CorpusUseCase::read`, reached through `ryo_lint::CorpusPort`. Row 10
   names `ryo_corpus::Stamp.identity`, which is now `Stamp.origin`'s `FileOrigin::Disk { identity }`.
3. **application/execute tests.tsv**, or whichever crate the reconcile names as owning build 139's `versions` slot grouping
   (corpus sheet 5a, perf row 50). It needs a counting test, "one path seen under two corpus values with one
   `FileOrigin::Disk { identity }` is read once". It was corpus tests.tsv row 9, which no contract over this crate can prove.
4. **tm-violations.md section 3.** The corpus row says entries are "missing", but tm-entries.md:137-139 has them. The record is
   stale.
5. **benchmarks/sheet.md:345.** The corpus bench adaptation says `ignore(root, files, skipped)` and `bytes: Arc<[u8]>`. It
   should say `ignore(root, beside, skipped)`, `inventory(listing)` and `FileVersion.bytes: FileBytes`. Line 586 cites
   `corpus/brief.md:49` for the strace line. That line is now the price.py strace command over fastapi, hono and ripgrep. Also
   note there that the `tm` image runs the pinned old SDK.
6. **mechanisms.md M35.** It says the memo goes "both in corpus as the language's FileProject (project decision 4)". The corpus
   sheet (5b, decision 1) keeps the memo here and hands the `impl FileProject` bridge to application/execute, because language
   may not import corpus. Align the row.
7. **Tastemaker, nu-hex adapter rules on outbound crates whose port moved to its user** (SURFACE 28 Nov: corpus, cache,
   scheduler). `adapter-binding`, `adapter-name` (`<Port><Dir>Adapter`), `core-fakes` and `port/factory-name` read a port's
   `src/outbound/<port>/interface.rs`. Since SURFACE, corpus's `src/outbound/corpus/` has no interface: its adapters implement
   the crate's own `CorpusUseCase`. stubs-specs.tsv:63 and :77 class these findings "outside this bead". They need one answer
   for every such crate. I recommend a nu-hex version in which an outbound crate's adapters may implement its own use case, so
   that each crate does not grow a port of its own.
8. **The stub workspace and the probe**: re-run them for the moved `check` path. DECISIONS.md and START.md also need
   regenerating by `decisions.py` for the new 15.7. Neither was run on the live folder here.

## Owner questions

- **15.7 (sheet 10, decision 7): one use case with five calls, or five use cases?** `CorpusUseCase { inventory, read, stat,
  observe_entry, observed }` shares one memo and one value per root per call, as build 139's `Environment` does. My pick is
  one contract use case with its contract beside it, which Tastemaker `use-case-methods` admits. Splitting it into five would
  add four traits and a sharing scheme that no caller asks for. Outbound/cache has the same shape with three calls.
