# domain/symbols: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.143)

Brief: `briefs/rereview.md`. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md (M2, M8, M12, M13), checks/review-prechecks.md,
dataflow.md, leaks.md, gate-outcome.md, stub-compile.md and this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv,
tests.tsv; code read-only at 2a207464c (`executor/src/finish.rs`, `finish/population.rs`, `reader_run/packet.rs`,
`check_session.rs`, `check_session/project.rs`, `check_session/frontier.rs`, `check_session/replay/closed_workers.rs`,
`language/src/domain/facts/{types,service}.rs`) and b4210de05c (`engine/benches/vec/finish.rs`).

Scripts run (from the contracts folder, before and after): check-plain, check-types, check-quotes, check-graph, check-di,
check-files, check-workorders, coverage, tests-coverage, leaks, dataflow, decisions, check-ledger. Before: one line for this
crate (check-workorders, brief.md:47). After: no line names domain/symbols in any of them. (Other crates' lines appear in
check-types, check-di, check-files, check-workorders, leaks, dataflow and decisions while 22 reviewers edit at once; none is
this crate's.) Not run, by the brief: checks/stub-workspace.py and cargo. A4, A5, B4, I5 and K3 are judged from the last
stub-compile.md result (29 crates, 0 errors, 0 warnings; the "check bites" probe on `BodyMatch`/`same` privacy) and
dataflow.md's last run (the probe 0 errors, 0 warnings) plus my reading of the revised listing: the revision only adds
public items with plain signatures and keeps every item the probe names (`FrozenDictionary::layer`, `Lookup::text`), so
nothing here should break the stub or the probe. The reconcile pass re-runs both.

**The main finding.** The MOVE of 29 Nov (mechanisms.md M12, M13, M2) withdrew decisions 2, 3 and 5 in the sheet's
section 10 and the summary, but the listing, the summary's API and promises, the perf section and the work order still
carried the withdrawn design. That design was one frozen dictionary with a layer per worker, the languages interning into
it, and answers keeping their own frozen dictionary. Under it the translating caller had no `base`/`same` (row 39 had no
listed home) and `Dictionary::seeded`, which M12 names, did not exist. The fixes make the listing state build 139's
mechanisms. A worker's own dictionary is seeded by copy (`seeded`, the tip's `install`, `declare_words`). The coordinator's
words are copied out for closed workers (`share`, the tip's `share_words`). A file's words are a layer over its language's
base (`layer`, the tip's `file_words`). The caller translates a lent column (`base`, `same`, `BodyMatch`, public again, the
tip's `base_count`/`base_changed`).

| check | before | fix | after |
|---|---|---|---|
| A1 three public sections, then NO LONGER PUBLIC | PASS: api.txt `# USE CASES`, `# PORTS`, `# FACTORIES (not a contract)`, `# NO LONGER PUBLIC` | none | PASS |
| A2 use cases one trait each; only reachable types public | PASS (domain reading): `Lookup`/`Intern` are concept interfaces, several methods allowed in a domain crate (tm-violations V39, V40 FIXED); the two values are public because every caller holds one (sheet 5 Surface) | `BodyMatch` now reachable from public `same` | PASS |
| A3 each port declared by its user | PASS: no port (api.txt `# PORTS # none`) | none | PASS |
| A4 implementer needs public | PASS: no port; stub-compile.md row `domain/symbols 37/31/31/0/0/6`, 0 errors | none | PASS (last stub result; reconcile re-runs) |
| A5 everything else private, with a reason | FAIL: api.txt NO LONGER PUBLIC gave `same`, `base`, `BodyMatch` "no caller or implementer outside the crate needs it", false under M13 (the translating caller at `packet.rs:107-108` needs `base_count`/`base_changed`) | the three moved to USE CASES with `[changed: REVIEW 29 Nov: A5 ..]`; NO LONGER PUBLIC says none private; sheet 5 Surface and the summary updated | PASS |
| A6 one factory per adapter, edges only | PASS: no factory | none | PASS |
| A7 listing equality in DONE WHEN | PASS: brief.md DONE WHEN line 1 (`cargo public-api .. listing-diff.py ryo_symbols`) | count updated to 39 public lines | PASS |
| B1 no public Option | PASS: check-plain 0 | none | PASS (check-plain 0) |
| B2 no bare primitives | PASS: check-plain 0 | new lines take/return only crate types | PASS |
| B3 one definition per concept | PASS: check-types, no symbols line | none | PASS |
| B4 enums list variants, structs fields | PASS: stub compile | `BodyMatch` variants listed in USE CASES | PASS (last stub result) |
| B5 no layout word | PASS: api.txt header lines 10-11; no Vec/map/offset in a signature | none | PASS |
| C1 long-lived deps through `new` | PASS: none (a domain value crate) | none | PASS |
| C2 no store across a method | PASS: check-di, no symbols line | none | PASS |
| C3 methods take what they act on | PASS: `intern(text)`, `text(id)`, `same(other)` | `seeded(words)`, `share()` act on their dictionaries | PASS |
| C4 generic injection, env trait past three | PASS: no injected type | none | PASS |
| C5 no `dyn` on a domain trait | PASS: none; sheet 9 "no caller names either as dyn" | none | PASS |
| C6 only edges name concretes | PASS: this crate names no implementation of another crate (IMPORTS: none) | none | PASS |
| C7 fixture in a few lines; a test through fakes | PASS: `Lookup` 3 methods, `Intern` 2; no collaborator to fake; the Lookup cases are run against both values (moves.tsv `lookup/service_test.rs`) | none | PASS |
| D1 spec matches namespace | PASS: tm-entries.md `domain-symbols` = `idiomatic.arch/domain` | none | PASS |
| D2 primitive file names | PASS: check-files, no symbols line | moves row population.rs:12-35 now lands in `intern/dictionary/value.rs` (primitive) | PASS |
| D3 one trait per concept in interface.rs, impl in service.rs, no I/O | PASS: sheet 5t tree | none | PASS |
| D4 length, no catch-all names | PASS: 5t tree, no `common`/`utils`/`shared`/`helpers` | none | PASS |
| D5 imports; IMPORTS = MAY IMPORT | PASS: check-graph; sheet 9 `IMPORTS: none`, brief 3 "no Ryo crate" | none | PASS |
| E1 no open tm-violations row | PASS: V9, V22, V28, V39, V40, V53, V54, V83 all FIXED | none | PASS |
| E2 crate entry and spec entry exist | PASS: tm-entries.md `crate-symbols`, `domain-symbols` at `crates/domain/idiomatic-sh-ryo-symbols` | none | PASS |
| E3 old-path rules re-versioned | PASS: no rule names a run dictionary (sheet 2, 3: the SDK entry re-exports the language's per-file items, not this crate's) | none | PASS |
| E4 relied-on new rules drafted | PASS: `static-domain-interfaces` (tm-entries 5c), `no-cell-copies` (6a, 6b) with intent and globs | none | PASS |
| F1 every live gain names a listed keeper | FAIL: row 39 is kept (M13) by the caller's translation, which needs `base`/`same`, both private; sheet 7 row 39 still argued decision 3 (A); M12's `Dictionary::seeded` absent | `base`, `same`, `BodyMatch` public; `seeded`, `share` added; sheet 7 rows 13, 39 and 9 revised; sheet 5 "MOVE, applied" | PASS: row 39 by `base`/`same`/`count`/`text`/`intern`; rows 21, 22 by `TextId` in the never-cleared seeded dictionary; row 13 room by `FrozenDictionary`/`layer` |
| F2 hot data stays in the store | PASS: no cell list here (texts, not cells); `share` copies words once per cross-file phase, as `share_words` | none | PASS |
| F3 allocation/crossing tests where hot data | PASS: the crate touches no table cells | none | PASS |
| F4 PERF TO HOLD complete | FAIL: brief 5 held "row 39 under decision 3 (A)", "decision 3's bar .. never a switch to option B" and listed row 13's frozen set as this crate's expected improvement, all withdrawn by M8/M12/M13 | brief 5 rewritten: gate cells, bar-cell rule, G1 +0.2%, G3 +0.5%; row 13 listed with its figures as not owed in this build (M8, M12) | PASS (gate-outcome.md's row-13 line still names this crate: Needs other crates 6) |
| G1 benchmarks still build | PASS: sheet 8 (fillers bench calls `clear` on a `Dictionary`); benchmarks sheet names nothing here | none | PASS |
| G2 stderr keys and events produced | PASS: the crate emits none and the gate reads none from it | none | PASS |
| H1 Owns is one thing, no "and" | FAIL: sheet 1 "each distinct text gets one dense number, and a number gives its text back" | "The text dictionary: one dense number per distinct text, read both ways." (sheet 1, api.txt header) | PASS |
| H2 each perf lever changeable inside the crate | PASS: sheet 7 "Aim 3" (layout private; `reserve` survives freeze/layer, and now share/seeded, inside the crate) | none | PASS |
| I1 no open choice; DONE WHEN starts with a command | FAIL: check-workorders `brief.md:47` (price-root-split prose) | the line is a `for .. price-root-split.py` command | PASS: check-workorders, no symbols line |
| I2 moves cover the concept, ranges real | PASS: coverage.py 0 failures | population.rs:12-35 destination now this crate (`share`/`seeded`); notes on finish.rs:299-354 rewritten for M2/M13; count recounted in brief 1 | PASS: coverage.py 0 failures |
| I3 tests carried or reasoned | FAIL: tests.tsv put seven restated or new tests in `src/intern/service.rs` (a source file, not its `service_test.rs` companion); no row proves `share_words`/`install` (the `67fc9724bc` bug's home, sheet 6 MISSING) | destinations moved to `intern/service_test.rs`; row `a_reserved_word_stays_reserved_across_share_and_seeded` added; sheet 6 row added; brief 4 says 17 rows | PASS |
| I4 every DONE WHEN runs as written, expected result stated | FAIL: the price-root-split line was prose; the `git grep` forbade `share_words`/`base_word_sym`, which M12/M13 keep with their callers | command form with `$E`/`$TAG` defined; grep narrowed to `BaseWords|FileWords|SharedWords` | PASS |
| I5 contracts compile together | PASS: stub-compile.md 0 errors 0 warnings | additions only | PASS (last stub result; reconcile re-runs) |
| J1 quotes match | PASS: check-quotes 1666/0 | no `@rev` quote added | PASS |
| J2 ledger fates | PASS: check-ledger 305/0 | none | PASS |
| J3 summary matches listing | FAIL: summary "the new crate is the one dictionary", promises 2 ("numbers below the frozen count .. every worker") and 3 ("nothing is copied per worker"), "Private now: 3 items" | summary API shows `seeded`, `share`, `base`, `same`, `BodyMatch`; promises 2, 3, 4 restated for seed and layer; "Private now: nothing" | PASS |
| K1 nodes and edges match the listing | PASS: dataflow.dot `cluster_ryo_symbols` has `Lookup`, `Intern` (interfaces), `Dictionary`, `FrozenDictionary` (values as adapters), three `implements` and one `extends` edge; no port, factory or env | none (inherent calls are not nodes) | PASS (dataflow.py regenerated it) |
| K2 dataflow.py passes | PASS: 0 failures before | none | PASS for this crate (its current failures name other crates only) |
| K3 probe type-checks | PASS: dataflow.md last run, 0 errors 0 warnings; the probe calls `programs.symbols().layer()` and `Lookup::text`, both kept | none in the probe (never fixed there) | PASS (last result; the path's meaning is stale: Needs other crates 2) |
| L1 no language concept | PASS: leaks.py 0 for this crate (the sheet's language names are gate workloads and a quoted bench path, not concepts) | none | PASS |
| L2 no rule or linter concept | PASS: leaks.py | none | PASS |
| L3 engine words declared by languages | PASS: the crate names no relation, kind or word | none | PASS |
| L4 benchmark packs only under tools/ and benchmarks | PASS: leaks.py, check-graph | none | PASS |

Fails before: A5, F1, F4, H1, I1, I3, I4, J3 (8). Fails after: none.

## Needs other crates (for the reconcile pass; not edited here)

1. **application/execute**: its moves.tsv row 68 says `reader.rs` `public_words`/`symbol` go "the language interns into the
   worker's layer (symbols decision 3, made)", withdrawn by M13. It moves `packet.rs:1-156` (row 66), the translation at
   `packet.rs:107-120` included, so its listing or sheet must call `Dictionary::base`, `FrozenDictionary::same` and the run
   dictionary's `Intern::intern`. It must keep `base_word_sym` and the previous base (a `FrozenDictionary` clone, the tip's
   `fact_word_base`), or say which crate does. The store's sheet line 576 also claims the translation: one owner. Its `open`
   seeds the worker with `Dictionary::seeded(programs.symbols())` (M12); `ScanScratch::symbols`'s tag says "seeded" but names
   no call.
2. **checks/dataflow_paths.py and dataflow.md** (path a step 31, path b step 32): "execute -> symbols `FrozenDictionary::layer`,
   owned layer over the frozen words". Under M12 this is `Dictionary::seeded(programs.symbols())`, a copy. The probe's
   `programs.symbols().layer()` (dataflow_paths.py:706) still type-checks but states the withdrawn mechanism. Fix it in the
   path table and the probe body.
3. **application/project (cross_file)**: the closed workers' seed is now `Dictionary::share` on the coordinator's dictionary
   (once per phase) and `Dictionary::seeded(&shared)` on each closed worker (the tip's `closed_workers.rs:249`, `:267`). Its
   sheet and listing should name both. symbols' moves.tsv row for `population.rs:12-35` now lands in this crate, not in
   cross_file's `domain/carry/service.rs`. `CrossFileAnswers.words` (the coordinator's dictionary `freeze`d) stands.
4. **outbound/language**: under M13 a file's words are `FrozenDictionary::layer` over the language's own base (the tip's
   `base_words`: a layer over `FrozenDictionary::default()`, fixed names interned, `freeze`). `fixed` is place + 1 again.
   Stale lines: `WalkEngine::fixed_ids` ("reserves its fixed names in the run's dictionary before it is frozen .. only under
   symbols decision 3 (A)"); `FixedIds` ("made before the run's dictionary is frozen, so the same in every worker"); moves.tsv
   rows 53 and 55 ("DECISIONS.md 3.3 made: a language interns into the worker's layer; no FileWords"); sheet line 311 and
   perf row 39 ("removes the per-file translation").
5. **languages**: api.txt header lines 9-10 ("the run's layer; symbols decision 3, Made 28 Nov: one dictionary; no
   `FileWords`") and line 17 (`ryo_language::FrozenDictionary` re-export) follow item 4.
6. **gate-outcome.md**: the "frozen prepared set shared by every worker" row (perf row 13; table line 164 and the dagster
   ten-worker wall line 97) still names symbols, programs, screen, operators and lint as carrying it. mechanisms.md M8 and
   M12 make it a later perf iteration. symbols' brief 5 now lists it as not owed in this build. programs, screen and
   operators still list it as theirs.
7. **application/screen**: `Screens::symbols` (private) says "every worker's `Dictionary` for this language is a layer of
   it"; under M12 and M14 each worker binds clause words into its own seeded dictionary.
8. **domain/programs**: `Programs::symbols()` is built by interning and reserving the declared words into
   `FrozenDictionary::default().layer()` then `freeze`. "A worker copies them" is `Dictionary::seeded`; its sheet can name the
   call.
9. **DECISIONS.md / START.md**: regenerate with `checks/decisions.py` once the store's summary/sheet numbering (its own
   failure today) is fixed. symbols now has 6 decisions, 3.6 open.

## Owner questions

- **3.6 The private layout of both values** (sheet section 10 item 6, summary decision 6). Build 139 has two layouts for
  this concept: the run's `Rc<[u8]>` texts with an `FxHashMap` (not Send) and the language's `WordSet` (each text boxed
  twice). The work order takes the parked `b4210de05c` form: one byte buffer, offsets, and a `hashbrown::HashTable<u32>`
  hashed with `FxBuildHasher`. It keeps the run's hash and its one probe, and `FrozenDictionary` must be Send + Sync anyway.
  **Recommend keeping the parked form.** It is a private representation, not one of mechanisms.md's mechanisms, and the
  gate (G1 +0.2%, allocator calls +0.5%) judges it. The work order follows this recommendation until the owner says
  otherwise.
