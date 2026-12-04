# Review prechecks: C2, D2, I1 (29 Nov, bead ryo-fmx3.1.13.23.4.133) (historical snapshot)

Run the named checks against the current contracts for the current findings.

The three read checks the PM chose, made scripts in `checks/` (REVIEW-CHECKLIST.md C2, D2, I1). Each prints one line per
failure and nothing when clean. This page lists what each found across all crates on 29 Nov, for the re-review. Nothing
here is fixed: the sheets have one editor, who fixes them. Re-run from the contracts folder (`build/ports/stage2/contracts`):

```
python3 checks/check-di.py; python3 checks/check-files.py; python3 checks/check-workorders.py
```

Proof of each script (scratch copies, deleted after): a known-good crate prints nothing and exits 0; the same crate with a
planted fault prints the fault and exits 1.

| Script | Known-good crate (prints nothing) | Planted fault (printed) |
|---|---|---|
| `check-di.py` | application/project `api.txt` | `Handover::take(&mut self, &mut S)` (takes the store); `Handover::open<S: ryo_table::Tables>(&self, impl ryo_table::StoreFactory<Store = S>)` (store parameter, factory per call): 3 lines |
| `check-files.py` | domain/symbols `moves.tsv` and sheet 5t tree | moves row to `src/lookup/helpers.rs`; tree file `lookup/words.rs`; `intern.rs` described as holding a `pub use`: 3 lines |
| `check-workorders.py` | inbound/lint `brief.md` | DONE WHEN line "the lint images look right"; "the builder decides which adapter; TBD.": 3 lines |
| `check-workorders.py`, the S9 split (SCOPE-R1 29 Nov) | every work order after the split | domain/table without its `INTEGRATOR (..):` half; domain/tree with `tm check crates/ryo` in its BUILDER half: 2 lines |

## C2: no method takes or returns the worker's store (`checks/check-di.py`)

3 failures. All three are methods that hand the worker's store across a signature. `PlanInputs::fill` takes it per call (the PICKS 29 Nov line in execute's api.txt: "`fill` takes the store `run` lends"); `ScanScratch::store` and `FileBuffers::store` return it from the scratch. Each is FAIL under C2 as written, or C2 needs the owner's exception for a lend inside one call.

**application/execute** (1)
```
application/execute/api.txt:60: ScanScratch::store returns the worker's store (&mut S)
```
**domain/operators** (2)
```
domain/operators/api.txt:114: FileBuffers::store returns the worker's store (&mut S)
domain/operators/api.txt:292: PlanInputs::fill takes the worker's store (&mut S)
```

## D2: destination files named by primitive (`checks/check-files.py`)

84 failures. Groups: two sheets have no section 5t Files list (`outbound/store`, `benchmarks`); domain crates move `acceptance.rs`/`acceptance.feature` into concepts (not a domain primitive, PATTERN.md section 3); concept-named files (`fillers.rs`, `source_location.rs`, `writer.rs`, `settings.rs`, `connection.rs`, the parser adapters' `walk.rs`/`output.rs`, outbound/language's `macros/*.rs` and `contract.rs`, python's `domain/binding_*.rs`, relations' `indent_region.rs` and `mention.rs` beside the item directories, sdk `resources/languages.rs`, describe's `src/inbound.rs` with no `inbound/` directory; tools/benchmark's `application/*_profile.rs`); module files the sheets describe as holding more than `mod` lines (cli `resources/<resource>.rs`, sdk `resources/linter.rs`).

**benchmarks** (19)
```
benchmarks/sheet.md: no section 5t "Files" list: D2 has nothing to check against
benchmarks/moves.tsv:13: tools/profile_tools/src/heap.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:15: tools/profile_tools/src/report.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:45: tools/benchmark/src/application/check_profile.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:46: tools/benchmark/src/application/corpus_profile.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:63: tools/benchmark/src/application/image_profile.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:83: tools/benchmark/src/application/measurement/phases.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:92: tools/benchmark/src/application/profile_evidence.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:93: tools/benchmark/src/application/profile_images.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:94: tools/benchmark/src/application/profile_workload.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:500: tools/benchmark/src/outbound/context/adapters/local/writer.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:529: tools/benchmark/src/outbound/engine/adapters/local/writer.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:548: tools/benchmark/src/outbound/evidence/adapters/bmf/connection.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:569: tools/benchmark/src/outbound/executables/adapters/cargo/settings.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:600: tools/benchmark/src/outbound/execution/adapters/timed/settings.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:748: tools/benchmark/src/outbound/receipts/adapters/local/writer.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:807: tools/benchmark/src/outbound/suite/adapters/local/writer.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:823: tools/benchmark/src/outbound/worker/adapters/json/connection.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
benchmarks/moves.tsv:849: tools/benchmark/src/outbound/workspace/adapters/git/settings.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
```
**outbound/store** (1)
```
outbound/store/sheet.md: no section 5t "Files" list: D2 has nothing to check against
```
**domain/operators** (4)
```
domain/operators/moves.tsv:391: crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/prepare/acceptance.feature: not a primitive file name
domain/operators/moves.tsv:392: crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/prepare/acceptance.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
domain/operators/moves.tsv:397: crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/run/acceptance.feature: not a primitive file name
domain/operators/moves.tsv:398: crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/run/acceptance.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
```
**domain/programs** (4)
```
domain/programs/moves.tsv:14: crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src/load/acceptance.feature: not a primitive file name
domain/programs/moves.tsv:15: crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src/load/acceptance.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
domain/programs/moves.tsv:43: crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src/load/acceptance.feature: not a primitive file name
domain/programs/moves.tsv:44: crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src/load/acceptance.feature: not a primitive file name
```
**domain/relations** (2)
```
domain/relations/moves.tsv:244: crates/ryo/crates/domain/idiomatic-sh-ryo-relations/src/catalog/collections/relations/indent_region.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
domain/relations/moves.tsv:280: crates/ryo/crates/domain/idiomatic-sh-ryo-relations/src/catalog/collections/relations/mention.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
```
**domain/ryoql** (2)
```
domain/ryoql/moves.tsv:142: crates/ryo/crates/domain/idiomatic-sh-ryo-ryoql/src/check/acceptance.feature: not a primitive file name
domain/ryoql/moves.tsv:143: crates/ryo/crates/domain/idiomatic-sh-ryo-ryoql/src/check/acceptance.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
```
**edges/sdk** (3)
```
edges/sdk/moves.tsv:37: crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/src/resources/languages.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
edges/sdk/sheet.md:352: src/resources/linter.rs: module file holds more than mod lines per the sheet (the re-exports)
edges/sdk/sheet.md:355: src/resources/languages.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
```
**inbound/describe** (1)
```
inbound/describe/moves.tsv:7: crates/ryo/crates/inbound/idiomatic-sh-ryo-describe/src/inbound.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
```
**languages** (40)
```
languages/moves.tsv:93: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/inbound/use_cases/walk/fillers.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:94: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/inbound/use_cases/walk/model_fills.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:96: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/inbound/use_cases/walk/named/imports.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:97: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/inbound/use_cases/walk/source_location.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:121: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/application/literal_expression_parsing.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:131: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/binding_lookup.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:132: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/binding_observations.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:133: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/binding_resolution.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:138: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/binding_states.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:139: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/binding_uncertainty.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:163: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/fields.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:174: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/imports.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:245: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/read_scratch.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:261: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/scopes.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:268: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/domain/siblings.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:304: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/outbound/syntax/adapters/ruff_python_parser/embedded.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:307: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/outbound/syntax/adapters/ruff_python_parser/walk.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:308: crates/ryo/crates/languages/idiomatic-sh-ryo-python/src/outbound/syntax/adapters/ruff_python_parser/walker.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:371: crates/ryo/crates/languages/idiomatic-sh-ryo-typescript/src/inbound/use_cases/walk/fillers.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:372: crates/ryo/crates/languages/idiomatic-sh-ryo-typescript/src/inbound/use_cases/walk/source_location.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:429: crates/ryo/crates/languages/idiomatic-sh-ryo-typescript/src/domain/syntax/reading.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:443: crates/ryo/crates/languages/idiomatic-sh-ryo-typescript/src/outbound/syntax/adapters/oxc_parser/output.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:490: crates/ryo/crates/languages/idiomatic-sh-ryo-rust/src/inbound/use_cases/walk/fillers.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:491: crates/ryo/crates/languages/idiomatic-sh-ryo-rust/src/inbound/use_cases/walk/source_location.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:492: crates/ryo/crates/languages/idiomatic-sh-ryo-rust/src/inbound/use_cases/walk/tape.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:632: crates/ryo/crates/languages/idiomatic-sh-ryo-go/src/inbound/use_cases/walk/fillers.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:720: crates/ryo/crates/languages/idiomatic-sh-ryo-go/src/domain/walked/fact_notes.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:721: crates/ryo/crates/languages/idiomatic-sh-ryo-go/src/domain/walked/names.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:722: crates/ryo/crates/languages/idiomatic-sh-ryo-go/src/domain/walked/signatures.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:723: crates/ryo/crates/languages/idiomatic-sh-ryo-go/src/domain/walked/syntax.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:761: crates/ryo/crates/languages/idiomatic-sh-ryo-html/src/inbound/use_cases/walk/fillers.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:790: crates/ryo/crates/languages/idiomatic-sh-ryo-html/src/outbound/syntax/adapters/swc_html_parser/output.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:821: crates/ryo/crates/languages/idiomatic-sh-ryo-css/src/inbound/use_cases/walk/fillers.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:852: crates/ryo/crates/languages/idiomatic-sh-ryo-css/src/outbound/syntax/adapters/cssparser/walk.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:883: crates/ryo/crates/languages/idiomatic-sh-ryo-markdown/src/inbound/use_cases/walk/fillers.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:923: crates/ryo/crates/languages/idiomatic-sh-ryo-markdown/src/outbound/syntax/adapters/pulldown_cmark/walk.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:955: crates/ryo/crates/languages/idiomatic-sh-ryo-json/src/inbound/use_cases/walk/fillers.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:988: crates/ryo/crates/languages/idiomatic-sh-ryo-json/src/outbound/syntax/adapters/jsonc_parser/walk.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:1025: crates/ryo/crates/languages/idiomatic-sh-ryo-toml/src/inbound/use_cases/walk/fillers.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
languages/moves.tsv:1059: crates/ryo/crates/languages/idiomatic-sh-ryo-toml/src/outbound/syntax/adapters/toml_parser/walk.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
```
**outbound/language** (7)
```
outbound/language/moves.tsv:15: crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src/macros/fills.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
outbound/language/moves.tsv:87: crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src/macros/link.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
outbound/language/moves.tsv:88: crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src/macros/fills.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
outbound/language/moves.tsv:89: crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src/macros/reads.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
outbound/language/moves.tsv:90: crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src/macros/statements.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
outbound/language/moves.tsv:91: crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src/macros/catalog.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
outbound/language/moves.tsv:93: crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src/contract.rs: not a primitive file name, and no directory of that name beside it (a file named by its concept)
```
**edges/cli** (1)
```
edges/cli/sheet.md:328: src/resources/<resource>.rs: module file holds more than mod lines per the sheet (the `*Command` enum and its `run`)
```

## I1: work orders with no open choice and only command DONE WHEN lines (`checks/check-workorders.py`)

20 failures. No BLOCKED ON OWNER, "builder decides", TBD, "to be decided", "choose" or open "either ... or" is left in any work order. Every failure is a DONE WHEN line that is not a command: the gate lines ("gate-nocopy.md G1 ... print PASS", "at the gate: ...", "price-root-split.py by crate ..."), plan's and languages' prose lines, and benchmarks' PRECONDITION line. The script judges the first word only; prose in a command's arguments (corpus's `strace ... on the tm image over the Tastemaker check`, plan's `python3 ... over the regenerated oracle`) is the reviewer's (I4).

**application/execute** (1)
```
application/execute/brief.md:76: DONE WHEN line is not a command: at the gate: PRICE_BY_CRATE=1 MECH_PROJECT=<p> python3 one-engine/scripts/price-root-split.py <tag>   shows ryo_execute:
```
**application/project** (1)
```
application/project/brief.md:72: DONE WHEN line is not a command: at the gate: window-warm.py Django warm and one-edit cells within the bars of 5; price-root-split.py with PRICE_BY_CRATE
```
**application/screen** (1)
```
application/screen/brief.md:66: DONE WHEN line is not a command: at the gate: build/ports/landing/landing-gate.sh step 4 pair counts equal build 139's; price-root-split.py with PRICE_BY
```
**benchmarks** (1)
```
benchmarks/brief.md:24: DONE WHEN line is not a command: PRECONDITION: the gate repair batch of decision 5 has landed (G2, G4, G5, G6, G7, G10, G11, G13 each with its planted fa
```
**domain/operators** (1)
```
domain/operators/brief.md:84: DONE WHEN line is not a command: gate-nocopy.md G1 (ryo_operators row), G2, G3, G4 print PASS; the lint images keep Ruff 412/413, Oxlint 2,644/2,687, Cli
```
**domain/plan** (2)
```
domain/plan/brief.md:71: DONE WHEN line is not a command: the 45 frozen answers of the command line's query run command test pass unchanged
domain/plan/brief.md:74: DONE WHEN line is not a command: gate-nocopy.md G1 (ryo_plan row), G2 print PASS; start-up at build 139 or better beyond noise on the three languages (ga
```
**domain/programs** (1)
```
domain/programs/brief.md:66: DONE WHEN line is not a command: gate-nocopy.md G1 (ryo_programs row), G2 print PASS; start-up and the ten-worker wall within build 139
```
**domain/relations** (1)
```
domain/relations/brief.md:63: DONE WHEN line is not a command: price-root-split.py by crate (gate-nocopy.md G1): ryo_relations no more than +0.2%   (run by the integrator)
```
**domain/ryoql** (1)
```
domain/ryoql/brief.md:76: DONE WHEN line is not a command: gate-nocopy.md G1 (ryo_ryoql row) prints PASS; start-up within build 139 on the three languages
```
**domain/symbols** (1)
```
domain/symbols/brief.md:47: DONE WHEN line is not a command: price-root-split.py by crate (gate-nocopy.md G1): ryo_symbols no more than +0.2%   (run by the integrator)
```
**domain/table** (1)
```
domain/table/brief.md:53: DONE WHEN line is not a command: price-root-split.py by crate (gate-nocopy.md G1, PRICE_BY_CRATE=1): ryo_table and every crate no more than +0.2%   (run 
```
**domain/tree** (1)
```
domain/tree/brief.md:52: DONE WHEN line is not a command: price-root-split.py by crate (gate-nocopy.md G1): ryo_tree no more than +0.2%   (run by the integrator)
```
**languages** (2)
```
languages/brief.md:67: DONE WHEN line is not a command: the Ruff, Oxlint and Clippy parity suites and the Tastemaker check give the parity of line 5
languages/brief.md:69: DONE WHEN line is not a command: gate-nocopy.md G1, G3, G4 lines for the nine crates print PASS
```
**outbound/cache** (1)
```
outbound/cache/brief.md:55: DONE WHEN line is not a command: gate-nocopy.md G1 and G3 lines for ryo_cache print PASS
```
**outbound/corpus** (1)
```
outbound/corpus/brief.md:51: DONE WHEN line is not a command: gate-nocopy.md G1, G3, G4 lines for ryo_corpus print PASS
```
**outbound/language** (1)
```
outbound/language/brief.md:62: DONE WHEN line is not a command: gate-nocopy.md G1, G3, G4 lines for ryo_language print PASS; window-warm.py Django warm and one-edit within line 5's cel
```
**outbound/scheduler** (1)
```
outbound/scheduler/brief.md:50: DONE WHEN line is not a command: gate-nocopy.md G1, G3, G4 lines for ryo_scheduler print PASS
```
**outbound/store** (1)
```
outbound/store/brief.md:54: DONE WHEN line is not a command: gate-nocopy.md G1 (PRICE_BY_CRATE=1 row ryo_store), G2, G3, G4 print PASS
```
