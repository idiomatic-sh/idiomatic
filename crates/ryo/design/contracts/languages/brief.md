# Build languages

BEAD: ryo-fmx3.1.13.23.5.20            WORKTREE: /workspaces/ryo-build/languages
BRANCH: claude/ryo-tree-languages            PR BASE: claude/ryo-tree-corpus
CRATE: crates/ryo/crates/languages/idiomatic-sh-ryo-<lang>  (library ryo_<lang>), for <lang> in python, typescript,
   rust, go, html, css, markdown, json, toml: nine crates, one landing, the same landing as outbound/language

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.20 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.22 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

One crate per language. Each recognises its files, parses them with its parser library, writes the tree, fills the
catalog's facts, and reads its manifests. Each implements outbound/language's two use cases, `WalkUseCase` and
`ProjectUseCase`, privately and once: build 139's third copy, `ParseContract`, is dropped. An edge (the command line,
Tastemaker, a benchmark, the lint images) reaches a language only through `linked(I)` (python also
`linked_with_settings(PythonParserSettings, I)`), which hands back a `Result<ryo_language::LanguageConnection,
FixedNamesError>` (outbound/language decision 13) and passes the measuring adapter `I: ryo_language::Instruments` (a
`'static` trait, ledger L1) on to `link!`. A language depends on `ryo_language` alone (never the SDK) and composes its
own parser, manifest readers and notes codec inside `linked`. What each language fills does not change:
the same facts and rows as build 139.

Paths used below: $C, $S, $G and $P as BUILD.md "Paths" defines them (C =
/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts). E = /workspaces/ryo-poc-evidence/next. TREE = a
checkout of HEAD. IMAGES = the images build/ports/images.sh builds from HEAD. TAG = the integrator's
price-line-run.py tag
(gate-nocopy.md G1 step 1). Revisions: tip = 2a207464c (build 139), main = f4ae3bd802, B133 = f0219b3b3.

| File | What it gives you |
|---|---|
| spec.md | what the crates are: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface: 83 public lines, all FACTORIES (python 34, typescript 12, rust 7, the other six 5 each) |
| moves.tsv | every file to move, from where, and how it changes (1,275 rows, all 10,761 tip files under crates/ryo/languages) |
| tests.tsv | every test that must pass (398 rows) |
| sheet.md | the evidence: 5 the drafted interface, 5t files and Tastemaker, 5v call sites of the author library's named answers and the kit call sites, 5w enum variants, 5L the move of `indent-region` and `mention`, 5x every lint silencer of the moved code, 5r notes for other crates, 7 perf, 8 benchmarks, 9 checks, Profiling |
| fit.rs | the compile probes: the moved code's calls through `ryo_language` alone, compiled into all nine stubs |
| outbound/language/api.txt | the words a language writes |
| ../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../upgrades.md | The speed upgrades this crate carries are in `upgrades.md` section 5; they are part of this build, not later. |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py $C <out>`
3. Make each crate its own workspace root (empty `[workspace]`), `idiomatic-sh-ryo-language` an absolute path into
   `<out>`, build 139's lock beside it, resolved offline. Use BUILD.md step 3's standalone workspace lint tables.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (1) | `idiomatic-sh-ryo-language` only, every word through its re-exports (103 lines); the kit is `ryo_language::Instruments`; `InstrumentsOff`, `RecordingInstruments`, `reports_every_point` come through `ryo_language` (the last two behind its `fixtures`) |
| Dev | dhat, divan, Rust tempfile and the language kit fixtures. Catalog fills use Collect::fill/read. Python and Rust compare borrowed local rows via fill_named/read_named with &INDENT_REGION and &MENTION respectively. |
| Outside crates | each language's parser libraries at build 139's versions (its Cargo.toml at 2a207464c and build 139's lock), below; no SDK in any of them |

| Language | Outside crates |
|---|---|
| python | num-bigint, num-traits (R3, `as_conversions`), strum, serde, serde_json, toml, pyproject-toml, pep508_rs, thiserror, postcard, ruff_python_parser, ruff_python_ast, ruff_text_size, unicode-properties |
| typescript | serde, postcard, serde_json, globset, thiserror, jsonc-parser, yaml_serde, strum, oxc_{allocator, ast, ast_visit, syntax, parser, span, semantic, cfg, regular_expression} |
| rust | thiserror, toml, serde, globset, rayon (its JobSchedulingPort, on the caller's pool), strum, cargo-platform, postcard, ra_ap_syntax, ra_ap_parser, unicode-ident, rustc-literal-escaper |
| go | postcard, serde, strum, thiserror, tree-sitter, tree-sitter-go |
| html | strum, swc_html_parser, swc_html_ast, swc_common, serde_json, swc_atoms |
| css | strum, cssparser |
| markdown | strum, pulldown-cmark |
| json | strum, jsonc-parser, serde_json |
| toml | strum, toml_parser, toml |

Decisions in force (spec.md section 10; DECISIONS.md 22.1 to 22.11):

| # | Decision |
|---|---|
| 1 | all nine on the one contract, `ParseContract` dropped, in the same landing as outbound/language |
| 2 | `walk()` off the product surface; `fixtures::walk()` in every language |
| 3 | the allocation test and the provider bench restored in all nine, plus python's and typescript's workloads |
| 4 | `ryo_language` re-exports the words a language writes, so the nine import it alone |
| 5 | the 96 comment-only files are deleted |
| 6 | `indent-region` and `mention` are python's and rust's named relations (owner D2) |
| 7 | python's process-wide name tables and per-thread scratch stay as build 139 |
| 8 | every lint silencer of the moved code goes, fixed by R3 |
| 9 | python renders one request: one outcome per request, the text interned, the reason kept by number |
| 10 | test support another crate calls is public behind `fixtures` |
| 11 | Compare each sample against the same read_tree traversal with a discard writer. |
| 12 | Apply the per-root Absent parent skip during the Python move (D7). |

## 2. Success criteria

Bar rule for every bar cell (gate-outcome.md "The rule"; BUILD.md Success): `median(new) <= median(build 139) x (1 +
   NF)`,
build 139 re-measured in the same quiet window, medians of three passes, NF the noise floor measured on build 139; never
   a
flat "+0.5%".

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean, each of the nine | no FAIL line, no warning | the `RUSTFLAGS=-Dwarnings cargo check` loop of section 5 | Builder |
| S2 | public interface | `listing-diff.py ryo_<lang>` prints nothing for all nine (83 public lines together) | the `cargo public-api --features fixtures` loop of section 5 | Builder |
| S3 | tests | tests.tsv, 398 rows: each language's rows pass, none ignored; the 2 Tastemaker rows pass at `tm check` | `cargo test -p idiomatic-sh-ryo-$L --features fixtures` | Builder (stub-free), Integrator |
| S4 | checklist | every applicable line of REVIEW-CHECKLIST.md A1-N59 PASS | section 4 | Builder, Integrator |
| S5 | same findings and parity | findings identical to build 139 on the 12 workloads; Ruff 412/413 and 411/413 on dagster, Oxlint 2,644/2,687, Clippy 1,015/1,015, Tastemaker 294/294 (parity suites: Ruff 12,770 cases, Oxlint 2,644, Clippy 1,015, unchanged) | landing-gate.sh step 1 | Integrator |
| S6 | frozen routes | each language's `tests/routes` counts and digests unchanged; rename only IndentRegion to indent-region and Mention to mention | `cargo test -p idiomatic-sh-ryo-$L --features fixtures` | Builder |
| S7 | G1 instructions, each language crate | every CRATE ryo_<lang> line of at least 1% of the total within +0.2% of build 139 (a smaller crate is judged inside the total) on fastapi, dagster, hono, ripgrep, root (Callgrind exclusive Ir, gate-nocopy.md:87) | the `price-root-split.py` loop of section 5 | Integrator |
| S8 | G1 program total | +0.2% or less on the same five | the same run | Integrator, gate |
| S9 | G3 allocator calls | one MALLOC line per project, delta +0.5% or less (gate-nocopy.md:89) | the `price-malloc-calls.py` loop of section 5 | Integrator |
| S10 | G4, G5 symbols | 0 `profile_tools`, `RecordingInstruments`, `Crossings`, `CountingStore`, `dhat` symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo` | the `nm` loop of section 5 | Integrator |
| S11 | bar cells: Ruff (dagster, Django, pandas, fastapi), Oxlint (hono, vite), Clippy (ripgrep, clap): CPU one worker, peak one worker, ten-worker wall | each cell `<= b139 x (1 + NF)` (table below) | gate-window.py, gate-compare.py | gate |
| S12 | Django instructions (perf row 39) | Callgrind total on Django at build 139's or better (fills intern in the file dictionary; the store's lent-column read translates through the word cache) | the price line on Django | gate |
| S13 | landing-gate lines (per-file points) | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; typescript also on hono, rust also on ripgrep; go, html, css, markdown, json, toml: their provider bench at N and 4N no worse than build 139's | section 3 item 6 | Integrator |
| S14 | Python namespace probes and I001 evaluation | Python one-worker CPU better than build 139 beyond NF; price the namespace and environment residual on fastapi; benchmarks holds I001’s 587 findings | upgrades §§5, 7 and gate-outcome §8.4 | gate |
| S15 | the move of `indent-region` to python and `mention` to rust | Ruff noqa-ranges on dagster and Tastemaker rules reading mention (gate-outcome.md) | S5, S7 | Integrator |

Bar cells (gate-outcome.md:299-354; build 139 = nf139 median; NF = noise floor):

| Bench (language) | CPU one worker b139 / NF | Peak heap one worker b139 / NF | Ten-worker wall b139 / NF |
|---|---|---|---|
| dagster (python) | 18.167 CPU-s / 0.75% | 419.3 MiB / 0.00% | 4,385.3 ms / 1.15% |
| Django (python) | 8.195 CPU-s / 1.30% | 386.1 MiB / 0.00% | 1,898.9 ms / 1.90% |
| pandas (python) | 10.260 CPU-s / 1.85% | 361.3 MiB / 0.00% | 2,141.9 ms / 2.58% |
| fastapi (python) | 1.990 CPU-s / 1.67% | 240.0 MiB / 0.00% | 807.1 ms / 3.95% |
| hono (typescript) | 0.749 CPU-s / 1.55% | 94.2 MiB / 0.00% | 189.6 ms / 5.32% |
| vite (typescript) | 1.327 CPU-s / 0.49% | 97.6 MiB / 0.00% | 328.7 ms / 10.55% |
| ripgrep (rust) | 0.394 CPU-s / 1.64% | 95.5 MiB / 0.00% | 117.7 ms / 8.84% |
| clap (rust) | 0.462 CPU-s / 2.34% | 67.9 MiB / 0.00% | 129.2 ms / 16.36% |

go, html, css, markdown, json and toml have no bar cell: their files run only in their provider benches.

## 3. Steps

1. CREATE THE CRATES
   Cargo.toml, each of the nine (its moves.tsv row, rewritten):
   - `[package] name = "idiomatic-sh-ryo-<lang>"`, `[lib] name = "ryo_<lang>"`.
   - `[dependencies]` idiomatic-sh-ryo-language and the outside crates of section 1; python drops its unused optional
     `ryo_relations` (Cargo.toml:35, :60 at 2a207464c).
   - `[dev-dependencies]` idiomatic-sh-ryo-language with `features = ["fixtures"]`, the crate itself with `fixtures`,
     `dhat` (build 139's lock) and divan. Rust retains tempfile for consulted_test.rs.
   - `[features] fixtures = ["idiomatic-sh-ryo-language/fixtures"]` (python: `["idiomatic-sh-ryo-language/fixtures",
     "dep:serde_json"]`, serde_json optional as at the tip): the fixtures return `ryo_language::contract` types, which
     exist only behind the language crate's `fixtures`, and B3 builds the library without dev-dependencies.
   - `[lints] workspace = true`: build 139's lint tables, no rule excused (R3).
   - `[[test]] name = "allocation"` restored; `[[bench]] name = "provider"`, `harness = false` (python and typescript
     build their performance workloads in the same target).
   - Register points in all nine manifests and growth in the eight with tests/growth.rs. Verify their cases with
     cargo test --features fixtures --test points -- --list and the corresponding growth target.
   - Each crate's `tastemaker.toml`: `contracts = ["ryo_language::*"]`.
   The tree, the same shape in all nine (every destination is in moves.tsv, one row per file):

   ```text
   idiomatic-sh-ryo-<lang>/
   ├── Cargo.toml                      # manifest: ryo_language alone among Ryo crates, the parser libraries; feature fixtures
   ├── tastemaker.toml                 # `contracts = ["ryo_language::*"]`
   ├── benchmarks/                      # the crate's benchmarks; never built into the product
   │   └── provider/                    # the provider bench, restored in all nine
   │       └── bench.rs                # the provider bench: walk, fill per relation, project, at N and 4N
   ├── tests/                          # integration tests
   │   ├── allocation.rs               # allocations_of_linked against the parser alone (dhat), per-column crossing, steady fill
   │   ├── growth.rs                   # growth_harness_holds (the eight without python's harness)
   │   ├── points.rs                   # <lang>_enters_every_point
   │   ├── numbered.rs                 # the numbered visit
   │   ├── conformance/                # rows against the hand-written fixtures
   │   ├── routes/                     # the frozen tables
   │   └── fixtures/                   # the source files the tests read
   └── src/                            # the crate's code
       ├── lib.rs                      # linked; `#[cfg(any(test, feature = "fixtures"))] pub mod fixtures;` `#[cfg(test)] mod cases;`
       ├── lib_test.rs                 # linked_links_the_language: reaches the public items no unit test calls
       ├── cases.rs                    # the case-table harness (unit tests only)
       ├── inbound/                     # the use cases the language implements
       │   ├── use_cases.rs            # module file: `mod project; mod walk;`
       │   └── use_cases/               # the walk and the project reader
       │       ├── walk.rs             # module file of the walk
       │       ├── walk/                # the walk: one pass per file
       │       │   ├── use_case.rs     # the WalkUseCase impl (with the IdentifierTest unit type: python, rust, typescript)
       │       │   ├── service.rs      # its Fillers impl
       │       │   ├── readers/        # readers: <concept>.rs and <concept>/composition.rs (python's six, its model, source_location)
       │       │   ├── fixtures.rs     # module file: `mod contract;`
       │       │   └── fixtures/        # test support for the contract above
       │       │       └── contract.rs # walk_contract_cases: ryo_language::contract::walk(&crate::fixtures::walk(..))
       │       ├── project.rs          # module file of the project reader (python, typescript, rust, go)
       │       └── project/             # the project reader: manifests, repository-wide facts
       │           ├── use_case.rs     # the ProjectUseCase impl (python also service.rs)
       │           ├── fixtures.rs     # module file: `mod contract;` (python, typescript, rust, go)
       │           └── fixtures/        # test support for the contract above
       │               └── contract.rs # project_contract_cases: ryo_language::contract::project (the same four)
       ├── domain/                     # the language's own concepts: <concept>.rs and <concept>/service.rs (types.rs, constants.rs, <part>/service.rs)
       │   ├── relations/               # the relations the language fills
       │   │   └── collections/        # <relation>/item.rs: the FillItem items
       │   └── manifests/               # the manifests the language reads
       │       └── collections/        # <manifest>/item.rs: the ManifestItem items
       ├── outbound/                    # the adapters to outside libraries
       │   ├── syntax/                  # the syntax port: the parser library
       │   │   └── adapters/           # <parser>/adapter.rs, factory.rs, writer.rs, writer/service.rs: the parser library behind the walk
       │   └── <port>/                  # each other port of the language
       │       └── adapters/           # <adapter>/adapter.rs, schemas.rs (manifest_reading, notes, module_context, job_scheduling, ...)
       ├── settings.rs                 # python only: module file of the settings
       ├── settings/                   # python only: types.rs, parser_settings.rs, parser_settings/value.rs
       ├── fixtures.rs                 # test support behind `fixtures`
       └── fixtures/                   # the fixture modules (*.rs; python's walking/visit.rs, R2; typescript's contracts.rs)
           └── relations/              # <relation>.rs: one `include!` of its expected.rs each (R3, inline_modules)
   ```

   Every `<dir>.rs` beside its directory holds only `mod` lines, given on its moves.tsv row. No file named by its
      concept
   (R1) and none over 400 lines (R2), item 2.

2. MOVE THE CODE (moves.tsv, 1,275 rows, covering all 10,761 tip files under crates/ryo/languages)

   For the B133 adapter suites port each language's own syntax/fixtures/contract.rs helpers locally.
   table_of uses the case adapter, file kind count and production writer. Walk positions in preorder, decode each
   kind and original byte span. Check root parent/subtree containment and compare the ordered elements, error recovery,
   diagnostics and pinned dumps with that case's B133 expectations.

   Counts: 589 path-only, 317 signature, 186 rewritten, 20 restored-main, 15 restored-133, 148 left-behind = 1,275.

   | Language | Rows | path-only | signature | rewritten | restored-main | restored-133 | left-behind |
   |---|---|---|---|---|---|---|---|
   | python | 414 | 162 | 95 | 56 | 2 | 7 | 92 |
   | rust | 179 | 106 | 28 | 29 | 2 | 2 | 12 |
   | go | 162 | 79 | 49 | 28 | 1 | 1 | 4 |
   | typescript | 147 | 73 | 26 | 20 | 5 | 2 | 21 |
   | toml | 79 | 35 | 19 | 10 | 2 | 3 | 10 |
   | markdown | 78 | 35 | 28 | 11 | 2 | 0 | 2 |
   | json | 72 | 29 | 27 | 11 | 2 | 0 | 3 |
   | css | 68 | 29 | 25 | 10 | 2 | 0 | 2 |
   | html | 67 | 32 | 20 | 11 | 2 | 0 | 2 |
   | Tastemaker definitions (crates/ryo/tastemaker/{specs,rules}/..) | 9 | 9 | 0 | 0 | 0 | 0 | 0 |

   The base move: `2a207464c crates/ryo/languages/<lang>/** -> crates/ryo/crates/languages/idiomatic-sh-ryo-<lang>/**`,
   path-only, except:

   | Source | Destination | Change | What changes |
   |---|---|---|---|
   | Cargo.toml | same | rewritten | `ryo_language` alone among Ryo crates (item 1) |
   | src/lib.rs | same | signature | `linked<I>(I) -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError>` through `ryo_language::link!(name, walk: .., project: .., instruments: ..)` (no parse argument; the walk built once); `walk()`, `walk_with_settings()` leave the product surface |
   | tastemaker.toml | same | signature | `contracts = ["ryo_language::*"]` |
   | src/inbound/contracts/** (walk/contract.rs, walk/fillers.rs, project/contract.rs) | src/inbound/use_cases/** (contract.rs -> use_case.rs) | signature | the use cases by their full paths |
   | python src/inbound/contracts/parse/readers/** | src/inbound/use_cases/walk/readers/** | path-only | the fills under the wrong word |
   | every file that writes `&mut dyn Rows`, names NodeTable/NodeTableBuilder/node_table::, FileWords/facts::text/facts::fixed, an Option answer of the author library, or ParseUseCase/parse_engine | as its row | signature | the reason on its row (generic `Rows`, the tree's writer, the worker's `Dictionary`, the named answers of sheet 5v) |
   | src/fixtures/contracts.rs (go, rust, python); python walking.rs, configuration.rs, grown.rs | as its row | signature | `fixtures::walk()` replaces `fixtures::contracts::parse()`; python's `select`, grown and walking items another crate calls are public behind `fixtures` (decision 22.10) |
   | main typescript src/fixtures/contracts.rs | as its row | restored-main | `vue`, `svelte` (walks) and `bun`, `npm`, `pnpm`, `tsconfig` (project readers), each taking the kit, for the two restored workloads |
   | python src/inbound/contracts/walk/fillers.rs and the other eight walk services; python domain/rendering/** | as its row | signature | `render` answers one scalar outcome (decision 22.9); the other seven drop the `indent_region`/`mention` absence arms |
   | tests/conformance.rs, tests/routes.rs (all nine) | as its row | signature | the kit entries take &kit and then &mut collector; `linked(InstrumentsOff::new())?` |
   | new: lib_test.rs, walk/fixtures{.rs,/contract.rs}, project/fixtures{.rs,/contract.rs}, tests/points.rs, tests/growth.rs | as its row | rewritten | the new tests of item 5, each file on its own row |
   | main tests/allocation.rs (all nine), benchmarks/provider/bench.rs (eight; go's is re-pointed), typescript performance/{embedded, manifest_reading} | as its row | restored-main | restated on the walk (decision 22.3); python's tip fillers and manifest_reading benches built again |
   | B133 syntax adapter tests whose subject still exists: python 7, typescript 2, rust 2 (with its 18 inline scenarios), go 1, toml 3 | as its row | restored-133 | restated on the walk's tree |
   | python's `indent-region`, rust's `mention` (`named_declarations`, `Fillers::named`, the fill, its test, the frozen keys) | python `src/domain/indent_region/`, rust `src/domain/mention/` | rewritten / path-only from outbound/language's paths | the two relations become the language's own, filled through its named relation, the same rows; `named` written in all nine |

   Left behind:

   | File or range | Why |
   |---|---|
   | src/inbound/contracts/parse/contract.rs, parse.rs, python's parse/constants.rs | `ParseContract` only wraps the walk (decision 22.1) |
   | 96 comment-only files (python 61, typescript 17, rust 9, toml 7, go 1, json 1) | decision 22.5; rust's 4 parse fixtures are inputs and stay (tests/fixtures/manifests/patched/{app,y}/src/lib.rs, tests/fixtures/suite/valid/{0000_empty,0024_const_item}.rs) |
   | 27 module files that declared only husks | nothing left to declare |
   | 4 B133 adapter tests whose subject is gone | no subject |
   | the old-reader item tests whose code is gone | conformance holds the relations |

   148 rows in all, each with its reason on its row. Four rules apply to every row:
   - R1: a file named by its concept, `P/N.rs`, moves to `P/N/service.rs` (a reader's to
     `walk/readers/N/composition.rs`, a
     syntax adapter's traversal to `adapters/<library>/writer/service.rs`) and a new module file `P/N.rs` holds only
        `mod`
     lines (given on its row). The moved text is unchanged except: each `super::` gains one `super::` per added level;
        each
     `pub(super)` item becomes `pub(in crate::<P as a module path>)`; every caller's `P::N::Item` becomes
     `P::N::service::Item` (or `..::composition::Item`). A module file that held code (python `settings.rs`,
     `walk/named.rs`, typescript `fields/numbered.rs`) moves its code the same way; each row says where.
   - R2: a file over the 400-line rule (seven files) is split by the line ranges on its two rows; each part keeps the
     `use` lines its items name; an item one part names in the other becomes `pub(in crate::<the concept's module
     path>)` where it was private (struct fields included); every caller's path follows the item.
   - R3: no `#[allow]` or `#[expect]` moves (decision 22.8). The 141 attributes are listed by lint and site in sheet.md
     5x; each is deleted and the code fixed as below, with the same answers and the same algorithm:

     | Lint | Sites | Fix |
     |---|---|---|
     | `wildcard_enum_match_arm` | 67 | the `_` arm (or the binding standing for the rest) names the variants it stood for, as clippy's suggestion lists them; the arm's body is unchanged |
     | `too_many_lines` | 28 | fixtures and tests (`expected`, `sample`, `tree_of`, `column_kinds`, `subject`, `exercise`): split into private functions of the same file by groups of rows or cases, called in order; a function that is one exhaustive `match` from a fieldless enum to values (`kind_of`, the `From<NodeSchema>`/`From<TokenSchema>` tables, `nodes::category`): its arms listed in a local `macro_rules!` table that expands to the same `match`, as `kinds!` does; the per-node walkers (python `expression_fields`, `statement_fields`, schedule `walk`, `concrete_node_kind`; typescript `held`, `project`): split at arm or statement boundaries into private functions of the same file called with the same arguments; the G1 line of the crate holds their cost |
     | `as_conversions` | 13 | a fieldless enum's number (`field_bits`, `unknown`, eleven sites): a `const fn` `match` naming each variant's number, written by the same local table macro; python `constant_numbers` (two): `num_traits::ToPrimitive::{to_i128, to_f64}` (num-traits is in build 139's lock under num-bigint; a python dependency), the same IEEE results, and its `float_cmp` becomes `partial_cmp(..) == Some(Ordering::Equal)` |
     | `inline_modules` | 9 | each inline `mod <relation> { include!(..); }` of `fixtures/relations.rs` becomes `mod <relation>;` and a file `fixtures/relations/<relation>.rs` holding the `include!` with one `../` more |
     | `expect_used` | 6 | in a bench, fixture or test helper outside `#[test]`: `?` in a function answering `Result` (the bench's `main` answers it); the message goes into the error |
     | `unnecessary_wraps` | 5 | `linked_in` answers its value and the `reads!` model statement wraps it: `model linked: Linked = (Some(linked_in(input)))`; a test helper answers its value |
     | `too_many_arguments` | 3 | the arguments become one struct passed by value (`WalkedInput`, `NumberedVisit`, `ParsedVisit`), its fields named as the arguments were |
     | `trivially_copy_pass_by_ref` | 2 | take the value |
     | `large_include_file` | 2 | go's standard dump and output: split at line boundaries into bounded include_str! pieces and concatenate at compile time; preserve exact bytes |
     | one each | 6 | `panic`: `assert!` with the same message, as `walked` above it; `use_debug`: a `Display` wrapper whose `fmt` calls `Debug::fmt` of the `f64`, the same text; `print_stdout`: `writeln!` on `stdout().lock()`, answering `io::Result`; `empty_enum_variants_with_brackets`: `Inclusion(IgnoredTable) with a local empty deserializable struct`, which reads any table as `{}` did; `enum_variant_names`: drop the shared `Token` suffix and keep each name's text with `#[strum(serialize = "..")]`; `case_sensitive_file_extension_comparisons`: `rsplit_once('.')` with the extension compared exactly |

     The crate-level `expect(dead_code_pub_in_binary)` and `allow(dead_code)` of `lib.rs` go too: an item only unit
     tests
     reach is `#[cfg(test)]` (the case harness `cases` among them), and `lib_test.rs` reaches the public items no unit
     test calls. A site whose fix would change an answer or the algorithm is stopped on (section 6).
   Audit library code under the inherited Clippy lints even where no attribute occurs. Python annotation_evaluation,
   model/schedule, walker and named/imports and Rust tape use bounded native indices. In Python qualification keep
   FNV overflow and low bits in const byte conversions; in standard_library select RELEASE[0..5] in the validated
   minor match. Run Clippy on all targets with fixtures and warnings denied.
   - R4: an author-library free function a moved file calls (`languages::intern_derived(..)`, `languages::fixed(..)` and
     the other functions of outbound/language's section 6) is a method of its concept's unit service:
     `SymbolTableService.intern_derived(..)` with `use ryo_language::SymbolTable as _`, made by `Default`; this holds on
     every path-only row whose note says "paths become ryo_language".

3. MATCH THE INTERFACE (api.txt, 83 public lines, all FACTORIES; USE CASES none, PORTS none)

   | Crate | Lines | Public items |
   |---|---|---|
   | each of the nine | 5 (python, typescript and rust more) | `linked<I: ryo_language::Instruments>(I) -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError>`; behind `fixtures`: `mod fixtures`, `allocation_samples(I, dir)`, `fixtures::expected() -> ryo_language::contract::Fixtures`, `fixtures::walk<I>(I) -> impl ..walk::interface::WalkUseCase` |
   | python | 34 | the five above; `linked_with_settings<I>(PythonParserSettings, I)`; `mod settings`, `settings::parser_settings`, `settings::parser_settings::value`, `PythonParserSettings` (`Clone, Copy, Debug, Default, PartialEq, Eq, Hash`), `const fn PythonParserSettings::new(PythonTargetVersion)`, `settings::types`, `enum PythonTargetVersion` (Py37 .. Py315, Latest); `fixtures::walk_with_settings<I>(PythonParserSettings, I)`; `mod fixtures::contracts` and `pep621`, `pip`, `pipenv`, `poetry`, `uv`, each `<I>(I) -> impl ..project::interface::ProjectUseCase`; `mod fixtures::configuration`, `select`; `mod fixtures::grown`, `SHAPES`, `GrownShape`, `grown_source`, `GrownSource`, `GrownSource::bytes`; `mod fixtures::walking`, `declared_keys`, `DeclaredKey`, `walk_words`, `WalkWords`, `walked` |
   | typescript | 12 | the five above; `mod fixtures::contracts`, `vue`, `svelte` (`<I>(I) -> impl ..WalkUseCase`), `bun`, `npm`, `pnpm`, `tsconfig` (`<I>(I) -> impl ..ProjectUseCase`) |
   | rust | 7 | the five above; `mod fixtures::contracts`, `fixtures::contracts::project<I>(I) -> impl ..ProjectUseCase` |

   Each language implements `WalkUseCase` and `ProjectUseCase` by their full paths, privately, with no default bodies to
   inherit; it implements `IdentifierTest`, `FillItem`, `KeyedFillItem`, `ManifestItem`, `declared::Manifest`; it
   uses the kit’s ExpectedRow implementations for fixture types and calls the author library's services (`Builders`,
   `Decoded`, .., `Connection`) as
      api.txt's
   comment lines list. Not public: `walk()`, `walk_with_settings()` on the product surface;
   `PythonParserSettings::target_version`; `Case`, `cases`, `run`, `pieces`, `walked_keys`, `walked_rows`,
   `walked_structured`, `table_laws`; every line under NO LONGER PUBLIC, each with its reason.

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `ryo_<lang>::linked<I: ryo_language::Instruments>(I)` (all nine) | the measuring adapter, passed to `link!`; inside, the language composes its `SyntaxPort` (its parser library, held in `WalkPorts`, one `dyn` call per file) | edges/sdk, edges/cli (all nine), the lint images, the linter benches, Tastemaker |
   | `ryo_python::linked_with_settings<I>(PythonParserSettings, I)` | the parser setting (the Ruff bench's Python version) and the adapter | the Ruff benchmark |
   | python, inside `linked` | `ProjectContract::new(adapters, notes, module_context, instruments)`: manifest readers, notes codec, module context; a clone of the kit for its manifest and context points | itself |
   | rust, inside `linked` | `ProjectContract::new(.., scheduler: Arc<dyn JobSchedulingPort>, instruments)`: its job scheduler on the caller's pool; a clone of the kit for its spread point | itself |
   | `fixtures::walk<I>(I)`, python `walk_with_settings`, python `contracts::*<I>(I)`, rust `contracts::project<I>(I)` | the adapter (behind `fixtures`) | tests and provider benches |

   `I` is generic, never `dyn`. No row-at-a-time indirect call: the 45 hand-written `&mut dyn Rows` lines become
      generic.

   Never built or reached for inside a language: the SDK, the linter or the query engine; any Ryo crate but
   `ryo_language`; a store, dictionary or tree other than the ones `ryo_language` lends per file; a clock, allocator
   counter, tracing span or measuring adapter; a global or static, but python's process-wide name tables and per-thread
   scratch, kept as build 139 (decision 22.7).

   No flags. The only feature is the test-only `fixtures` (spec.md section 9 adds the nine to `test-only-features`). No
   environment read, no mode or boolean argument that picks an algorithm, no `cfg` switch beyond `test` and `fixtures`.

   | Build 139 flag or switch | What replaces it |
   |---|---|
   | F11: `RYO_ROUTES_RECORD`, `RYO_ROUTES_CORPUS`, `RYO_ROUTES_CORPUS_NAME` read by the conformance kit's `routes_frozen` | `routes_frozen` verifies only; `ryo_language::contract::record_routes` and `record_routes_corpus` are called by the `tools/routes_record` binary (outbound/language's kit) |
   | F17: the cli's nine per-language cargo features | the `ryo` composition passes all nine `linked(..)` connections (edges/cli) |
   | `ParseContract`, a second walk beside the walk | one walk, one project reader |
   | `walk()` on the product surface | `fixtures::walk()` behind `fixtures` |
   | python's `uses_project` answered `true` by the parse copy, `false` by the walk | the walk answers `true` (perf row 4) |

   Kept as data, not switches: `PythonParserSettings` and `PythonTargetVersion` (the language's configuration handed to
      its
   constructor, spec.md section 9). Measuring: item 6. Default compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 398 rows: 269 carried, 65 restated, 64 new)

   Every real `#[test]` at the tip is carried (the sheet's 500 counted 208 `#[test]` lines in rust's source fixtures,
   text the rust language reads, not tests).

   | Language | Carried | Restated | New | What the carried rows are |
   |---|---|---|---|---|
   | python | 74 | 25 | 10 | conformance (52 fixtures), routes, domain 40, manifests 7, manifest readers (pep621, pip, pipenv, poetry, uv), notes, module context, brace/format grammars, configuration, Ruff and ryoql-fragment case suites |
   | typescript | 38 | 4 | 7 | conformance (35), routes, domain 9, manifests 6, manifest readers (bun, npm, pnpm, tsconfig), embedded (svelte, vue), notes, the Oxlint case suite |
   | rust | 80 | 5 | 7 | conformance (25), routes, domain 52, walk 2, project 2, manifest, notes, pattern matching, repository, conditions, job scheduling, consulted, the Clippy case suite |
   | go | 29 | 3 | 7 | conformance (23), routes, domain 13, manifests 6, gomod reader, notes |
   | html | 10 | 6 | 6 | conformance (12), routes, domain 5, syntax adapter 2, project |
   | css | 11 | 5 | 6 | conformance (10), routes, domain 5, syntax adapter 3, project |
   | markdown | 10 | 6 | 6 | conformance (12), routes, domain 4, syntax adapter 3, project |
   | json | 9 | 6 | 6 | conformance (11), routes, domain 4, syntax adapter 2, project |
   | toml | 8 | 5 | 6 | conformance (11), routes, domain 4, syntax adapter, project |
   | Tastemaker | 0 | 0 | 2 | `tastemaker: idiomatic.ryo/language (one way in)`, `tastemaker: language-dependencies` |

   The new tests, by name:

   | Test | Proves | carried / restated / new |
   |---|---|---|
   | `walk_contract_cases` (walk/fixtures/contract.rs), all nine | the walk contract: `ryo_language::contract::walk(&crate::fixtures::walk(InstrumentsOff::new()))`; a fill under `Demand::Columns` or `Exists` writes every column of every row (ledger L59) | new |
   | `linked_links_the_language` (src/lib_test.rs), all nine | `linked(InstrumentsOff::new())` answers the language; every public item reached from the unit-test build (R3) | new |
   | `project_contract_cases` (project/fixtures/contract.rs): python, typescript, rust, go | the project contract | new |
   | `a_fill_crosses_once_per_column_and_never_per_row` (tests/allocation.rs), all nine | no per-row crossing (N23) | new |
   | `a_second_files_fill_allocates_no_column` (tests/allocation.rs, N and 4N files), all nine | steady-state fill (N22) | new |
   | `growth_harness_holds` (tests/growth.rs): the eight that lack python's harness | growth | new |
   | `<lang>_enters_every_point` (tests/points.rs, `RecordingInstruments::new()`), all nine | points (N42) | new |
   | `python_walk_answers_uses_project` (walk/use_case_test.rs) | python uses the project (perf row 4) | new |

   The restated tests, by name:

   | Language | Tests |
   |---|---|
   | all nine | `allocation (allocations_of_linked)` (tests/allocation.rs, restored from main: each sample's walk against the parser library alone, both counted through `dhat`); the numbered visit (tests/numbered.rs: `main`, python `a_python_file_is_lent_numbered`, toml `a_toml_file_is_lent_numbered`) |
   | css, html, json, markdown | `the_kind_count_is_the_count_of_the_languages_kinds`, `the_linked_provider_hands_the_engine_its_numbered_visit`, `the_walk_names_each_kind_and_each_field_at_its_code` (walk/use_case_test.rs) |
   | html, json, markdown, toml, go, typescript, rust, python | the B133 syntax adapter `succeeds` rows (swc_html_parser, jsonc_parser, pulldown_cmark walk_test, toml_parser adapter_test and walk_test, tree_sitter_go, oxc_parser, ra_ap_syntax, ruff_python_parser and its annotation, declaration, future (+ `uninitialized_locals_have_no_outer_use`), lexical, options, scopes services); rust, toml, typescript `fake_test` `succeeds` |
   | python | `indent_region: region columns preserve identities and byte coordinates`; key_facts, shape_facts, model names `succeeds`; manifests analyzed_source, project_namespace_membership `succeeds`, `each_import_of_a_module_of_the_repository_is_a_row_to_its_file`; `a_file_read_alone_has_the_rows_it_has_in_the_whole_request`; `the_python_files_are_examined_when_a_relation_of_the_links_is_asked_for`; walk `succeeds`, `refuses`, and the groups `absent`, `fixed`, `growth`, `keys` (`use_case_test/<group>/test.rs`) |
   | rust | `mention: a_row_is_5_numbers_in_column_order` |

   The `indent_region` and `mention` cases call fill_named and read_named with &INDENT_REGION or &MENTION.
      Compare decoded cells with the rows of the relation's `expected.rs`; no cell array held.

6. PROFILE
   TAKES INSTRUMENTS: `ryo_css::linked`, `ryo_go::linked`, `ryo_html::linked`, `ryo_json::linked`,
      `ryo_markdown::linked`,
      `ryo_python::linked`, `ryo_rust::linked`, `ryo_toml::linked`, `ryo_typescript::linked`, each `I:
         ryo_language::Instruments`
      (generic, never dyn); the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate
         images)
   POINTS: none of its own type (no `<Crate>Point`): each language enters `ryo_language::LanguagePoint` variants inside
      its
      own walk and project reader (spec.md section 9); every other point is placed by
         ryo_language:
      python `python.walk.syntax`, `python.walk.model` (per file), `python.project.manifest`,
         `python.project.context` (per run);
      typescript `typescript.walk.recognize`, `typescript.walk.syntax` (per file);
      rust `rust.walk.syntax`, `rust.walk.tree` (per file), `rust.project.spread` (per run);
      go `go.walk.syntax`, `go.walk.tree` (per file);
      html, css, markdown, json, toml `<library>.walk.syntax` (per file);
      all nine `<library>.walk.finished` around `FileTreeWriter::finished` (per file)
   Drive a separate project operation for Python and Rust. Check the actual parent and count for each file/manifest/
   context/spread invocation; reports_every_point checks membership and balance independently.
   NOT MEASURED AT A POINT: per element or row, measured out of process by crate:
      all nine: each tree element written inside the syntax adapter: none: per-element
      all nine: one `Fillers::<relation>` row written: none: per-row
      all nine: recognising a path (`recognizes`): none: per-element
      python crate: one file's note decoded: none: per-element
      rust crate: one project job: none: per-element
   SWAPPABLE PARTS: all nine: the parser library (syntax port), built in `linked` and held in `WalkPorts` (one `dyn`
      call per file);
      python crate: module context, manifest readers, notes codec, through `ProjectContract::new(adapters, notes,
         module_context, instruments)` inside `linked`;
      rust crate: the job scheduler, through `ProjectContract::new(.., scheduler: Arc<dyn JobSchedulingPort>,
         instruments)` inside `linked`
         (scheduler decision 16.5)
   OWNS: P34 rows in and out (the elements written at the walk points), P36 growth (the provider benches)
   BENCH: benchmarks/provider/bench.rs (`[[bench]] name = "provider"`, divan, harness = false) through the public
      `linked` and
      `fixtures` with `InstrumentsOff::new()`: `provider` (all nine): walk, fill per relation, project; python `fillers`
      registered; each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE:
      python `python.walk.syntax`, `python.walk.model` (per file): +0.2% instructions or less against build 139 on
         fastapi and dagster, with InstrumentsOff.
      typescript `typescript.walk.recognize`, `typescript.walk.syntax` (per file): +0.2% instructions or less
      against build
         139 on fastapi and dagster, with InstrumentsOff (no typescript there: also on hono, `vec_ts`).
      rust `rust.walk.syntax`, `rust.walk.tree` (per file): +0.2% instructions or less against build 139 on
         fastapi and dagster, with InstrumentsOff (no rust there: also on ripgrep, `vec_rust`).
      go, html, css, markdown, json, toml `<library>.walk.syntax`, go `<library>.walk.tree` (per file): +0.2%
      instructions
         or less against build 139 on fastapi and dagster, with InstrumentsOff (their own files run only in their
         provider benches: the bench at N and 4N no worse than build 139's).
      all nine `<library>.walk.finished` (per file): +0.2% instructions or less against build 139 on fastapi and
         dagster, with InstrumentsOff (typescript also on hono, rust also on ripgrep).
   MAY IMPORT: language (ryo_language) only; the kit is `ryo_language::Instruments`, and `InstrumentsOff`,
      `RecordingInstruments`, `reports_every_point` are its re-exports
   DONE WHEN: B6, I11, I12, I13

7. HOLD THE PERFORMANCE

   | Perf gain | Where | Depends on |
   |---|---|---|
   | upgrades §5 | Python classify skips the five child probes only for an Absent parent per root; Unknown is probed | fastapi one-worker CPU beyond NF; record residual environment and namespace instructions |
   | row 3: a loss build 139 carries (the I001 cost; open ryo-fmx3.1.16.13) | python's fills | every fill whole, as build 139 (outbound/language decision 12, M49): `FactSource::fill(.., &Demand, ..)`; `FillItem::fill(file, words, rows)` takes no demand |
   | row 4: the project environment only for a language that uses it | python's walk answers `uses_project` `true` | the walk's metadata |
   | row 5: the nine on the numbered column visit | each walk, wrapped once by `link!` in `NumberedWalk` | `WalkUseCase`; generic `Rows` |
   | row 12: fill on first use, per relation | each `Fillers::<relation>` called at most once per relation per file | `FactSource::fill` |
   | row 24: one provider call per file | each language's `Fillers::File` view, built once per file, lent to every fill | `FileTree` is `Sync` |
   | rows 31 and 44: python's binding and name fills; one parse per file | python `domain/binding_facts`, helpers made generic | generic `Rows` |
   | row 33: child ids placed by parent; one-pass walker | python `adapters/ruff_python_parser/writer/service.rs` through `FileTreeWriter`'s inherent calls (`set_syntax_acceptance`, `diagnose_with_metadata`, `embed`), never `dyn` | the tree's writer |
   | row 39: native reads as columns; texts to symbol ids (one `Dictionary`) | fills intern in the file dictionary; the store's lent-column read translates through the word cache | Django instructions at build 139's or better |
   | row 45: 21 rules as per-candidate checks | rule text in python/benchmarks/linters/ruff/rules/ | untouched |

   The shared fixture collector is Collect::new(CountingStore::new()); clear it between independent reads. Corpus
   verification calls routes_corpus_frozen. Recording calls record_routes_corpus(link, dir, language, roots, name,
   reason, kit, collector). Folder names match catalog spellings or normalized language declarations.
   Sort ExpectedCells, compare Reading, and require positive fixtures for spelled words. Borrowed local constants use ExpectedName::literal,
   ExpectedPath::literal, NodePlace::from_le_bytes and ExpectedFlag::TRUE. Generic catalog helpers carry the bound
   CatalogMembership: From<[Item; 0]>. Read the real token provider's order. Link each benchmark language with the
   run’s selected kit; allocate instrumentation in the selected executable. The metered worker flushes after join;
   collector commands preserve process deadlines and lock both provider sizes.

   Mechanisms not to change (mechanisms.md): M10 (selected-language metadata at the owner bind before workers), M13
   (a language's words and the
      run's,
   REVERT), M42 (the per-file walk, RELOCATE), M43 (the tree's home, RELOCATE). Columns and rows stay as at the tip; the
   frozen routes prove it.

   How each Success perf criterion is measured (all Integrator):

   | Criterion | Command (section 5) | Workload |
   |---|---|---|
   | findings and parity | `bash $E/build/ports/landing/landing-gate.sh HEAD $TREE $IMAGES` (step 1) | 12 workloads, Ruff, Oxlint, Clippy, Tastemaker |
   | G1 per language crate | the `price-root-split.py` loop with `PRICE_BY_CRATE=1` | fastapi dagster hono ripgrep root |
   | G3 | the `price-malloc-calls.py` loop | fastapi dagster hono ripgrep root |
   | G4, G5 | the `nm` loop over five images | tm vec vec_ts vec_rust ryo |
   | CPU, peak, ten-worker wall | the gate's gate-window.py and gate-compare.py (gate-outcome.md:71-78) | the eight benches |
   | growth, landing gate for the six without a bench workload | `cargo bench ... --bench provider -- --sample-count 3` | each provider bench at N and 4N |

   The benchmarks that prove it:

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | each language's provider bench (`benchmarks/provider/bench.rs`, restored in eight, go's re-pointed; python `fillers`, `manifest_reading`; typescript `embedded`, `manifest_reading`) | parse, walk, fill, project cost per language; linear growth; builds and prints the three growth measures per bench, no FAIL line | `for L in ..; do cargo bench -p idiomatic-sh-ryo-$L --bench provider --no-run; done`, then `-- --sample-count 3` | Builder compiles (`cargo check --all-targets`), Integrator runs |
   | Ruff (python/benchmarks/linters/ruff), Oxlint (typescript/..), Clippy (rust/..) parity | every rule gives the same answers (what each language fills is unchanged): Ruff 412/413 and 411/413 on dagster, Oxlint 2,644/2,687, Clippy 1,015/1,015, Tastemaker 294/294 | landing-gate.sh step 1; `python3 $E/build/one-engine/scripts/three-scores.py` | Integrator, gate |
   | 12-workload findings (short-check.sh) | findings identical to build 139; exits 0, every step PASS | landing-gate.sh step 1; `bash $E/build/ports/short-check.sh HEAD --images $IMAGES` | Integrator per layer, gate |
   | bar-table window (gate-window.py over the lint images) | CPU, peak, ten-worker wall of the Ruff, Oxlint, Clippy benches; exit 0, no cell FAILs | `bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate<rev> b139=$R new=<images>@<rev>"`, then `python3 -IB $E/build/tm-int/scripts/gate-compare.py gate<rev>` | gate |
   | price-line instructions by crate | G1 per language crate, the landing-gate lines; no BREACH line | the `price-root-split.py` loop of section 5 | Integrator |
   | price-malloc-calls | G3; no BREACH line | the `price-malloc-calls.py` loop of section 5 | Integrator |
   | allocation tests | per-column crossing, steady-state fill, `allocations_of_linked`; no FAIL line | `for L in ..; do cargo test -p idiomatic-sh-ryo-$L --test allocation; done` | Integrator |
   | conformance and frozen routes | the rows each language produces equal the hand-written fixtures and the frozen tables | `cargo test -p idiomatic-sh-ryo-$L --features fixtures` | Builder (stub-free), Integrator |
   | Tastemaker replay image (`tm --tm-batch`) | the Tastemaker workload links all nine through the new SDK, at build 139 within its floor (floor measured first) | the gate window | gate |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `idiomatic.ryo/language@0.5.0` per crate (`crates/languages/idiomatic-sh-ryo-{lang}`) | its walk and project use cases |
   | `crate-<lang>`, `nu-hex-<lang>` for each of the nine | tm-entries.md, the languages block |
   | `internal-package-allowlist` over `crates/languages/*/Cargo.toml` | `allowed-packages = ["idiomatic-sh-ryo-language"]` (V89) |
   | `idiomatic.ryo/provider-imports` | allows `ryo_language::*` (V90) |
   | `collection-members` | `ryo_language::FillItem` (relations, links) and `ManifestItem` (manifests) (V91) |
   | `item-contract`, `item-fixtures`, `absence-cites-the-standard` | re-pointed to `crates/languages/` |
   | each crate's own `tastemaker.toml` | `no-library-types-at-boundary` with `contracts = ["ryo_language::*"]`; `source-import-allowlist` and `client-at-adapter` unchanged |
   | `language-depends-on-ryo-only` 0.3.0; `test-only-features`; `no-language-names` | the allowlist names the language crate; `test-only-features` gains the nine `fixtures` (F15); `no-language-names` re-pointed |

## 4. Checklist

"outputs" = the `profiling.py outputs` loop of section 5 prints nothing for the line's measure, all nine libs
   (Integrator).
Lines marked n/a: profiling.md section 3 gives `n` for the nine (L9).

| Line | Check | Pass condition and how to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | USE CASES none, PORTS none, FACTORIES, NO LONGER PUBLIC | Builder |
| A2 | use cases are traits named like their directory; nothing else public but reachable types | no use case of its own; implements outbound/language's two privately | Builder |
| A3 | each port declared by the crate that uses it | needs no port | Builder |
| A4 | everything an implementer needs is public | the stubs build the fixtures and benches | Builder |
| A5 | everything else private, reasons listed | api.txt NO LONGER PUBLIC | Builder |
| A6 | one factory per adapter, only edges call them | `linked` per crate; python's `linked_with_settings` builds the same connection with the Ruff bench's setting | Integrator |
| A7 | public API equals api.txt line for line | the `cargo public-api` + `listing-diff.py ryo_$L` loop prints nothing | Builder |
| B1 | no public `Option` | `python3 $C/checks/check-plain.py` prints nothing for languages | Builder |
| B2 | no bare primitives in public signatures | check-plain.py; fixtures named (sheet 5v kit call sites) | Builder |
| B3 | one definition per concept | `python3 $C/checks/check-types.py` | Builder |
| B4 | every enum lists variants, every struct fields | compiles against api.txt; sheet 5w | Builder |
| B5 | no layout word in a signature | only `LanguageConnection` and python's settings | Builder |
| C1 | long-lived dependencies through `new` | the adapter through `linked`; each language composes its own adapters there | Builder |
| C2 | no store type in a method | `python3 $C/checks/check-di.py` prints nothing | Builder |
| C3 | methods take only what they act on | factories only | Builder |
| C4 | injected types generic; env trait past three deps | `I` generic | Builder |
| C5 | `dyn` only once per call or file | one `dyn` per file (syntax port); none per row once `Rows` is generic | Builder |
| C6 | only edges name concrete implementations | `linked` called by edges, benchmarks and Tastemaker only | Integrator (`tm check`) |
| C7 | a fixture implements each port in a few lines; a fake drives a test | the syntax fakes (`fake_test`), the walk and project contracts | Builder |
| D1 | spec matches namespace | Ryo `language` spec 0.5.0 per crate | Integrator (`tm check`) |
| D2 | every file a concept dir plus primitive name | `python3 $C/checks/check-files.py $C` prints nothing; R1 | Builder |
| D3 | behaviour one trait in interface.rs, impl in service.rs, no I/O in domain | domain concepts as `<concept>/service.rs`; I/O in adapters | Builder |
| D4 | no file over the length rule, no catch-all names | R2 splits the seven files over 400 lines | Integrator (`tm check`) |
| D5 | imports only what directions allow | `python3 $C/checks/check-graph.py`; IMPORTS `language` = MAY IMPORT | Builder |
| E1 | no open tm-entries.md section 5.15 row | V89, V90, V91, V92 FIXED | Builder |
| E2 | crate and spec entries exist at the new path | section 3 item 8 entries; `tm check` | Integrator |
| E3 | rules hard-coding old paths have new versions | `no-language-names`, the language spec 0.5.0, `language-depends-on-ryo-only` 0.3.0 | Builder |
| E4 | new rules relied on are drafted | tm-entries.md languages block and section 10 | Builder |
| F1 | every live gain names a listing item | section 3 item 7 table (rows 3, 4, 5, 12, 24, 31, 33, 39, 44, 45) | Builder |
| F2 | hot data stays in the store | columns cross whole | Builder |
| F3 | allocation tests where hot data is touched | allocation, steady fill, per-column crossing in all nine | Integrator |
| F4 | PERF names cells, bar rule, G1, improvements | S14 and the Python one-worker namespace gate | Builder |
| G1 | benchmarks reaching the crates still build | the `cargo bench ... --bench provider --no-run` loop; the Ruff bench's settings paths (sheet 5r item 1) | Integrator |
| G2 | stderr keys and events the gate reads still produced | none are the languages' (sheet 8 G2 line) | Integrator |
| H1 | "Owns" is one thing | one language per crate | Builder |
| H2 | each lever changeable inside one crate | row 3's fix, rows 31, 33, 44's python halves, row 45 | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 $C/checks/check-workorders.py $C` prints nothing for languages | Builder |
| I2 | moves.tsv covers every file | `python3 $C/checks/coverage.py` 0 failures (all 10,761 tip files) | Builder |
| I3 | tests.tsv carries every old test or says why | section 3 item 5 | Builder |
| I4 | DONE WHEN commands run as written, results stated | section 5; `$C`, `$E`, `$TREE`, `$IMAGES`, `$TAG` defined at the top | Builder |
| I5 | contracts compile together | stub workspace `cargo check` 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `python3 $C/checks/check-quotes.py` | Builder |
| J2 | no trait without a fate | `python3 $C/checks/check-ledger.py` | Builder |
| J3 | spec matches listing | spec.md section 5 against api.txt | Builder |
| K1 | dataflow.dot nodes match listing | each language's `linked` and fixtures factories | Builder |
| K2 | dataflow.py passes | `python3 $C/checks/dataflow.py` 0 failures | Builder |
| K3 | composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace with `-D warnings` | Builder |
| L1 | no language concept outside languages/ | `python3 $C/checks/leaks.py` 0 leaks (a language crate may name its language) | Builder |
| L2 | no linter or benchmark rule concept | leaks.py; `indent-region`, `mention` moved whole into python and rust | Builder |
| L3 | engine names no hard-coded relation or word | the LEAK grep of section 5 | Integrator |
| L4 | benchmark packs only under `languages/*/benchmarks/` | leaks.py, check-graph.py | Builder |
| M1 | a semantic family can be added without changing the contract | a new fact is a catalog relation and a fill item | Builder |
| M2 | no relation assumed filled by the parser | fills may use any library (typescript's `oxc_semantic`) | Builder |
| M3 | repository-wide answers reach rules | the project readers answer repository-wide | Builder |
| M4 | a whole-program phase could be added first | `resolve` runs before the files | Builder |
| M5 | nothing semantic folded or dropped | python's name resolution stays its fill | Builder |
| N1 | wall time P1 | outputs `P1-wall`; ten-worker wall cells | Integrator |
| N2 | CPU time P2 | outputs `P2-cpu`; CPU cells | Integrator |
| N3 | phase clocks P3 | n/a: produces no phase clock | - |
| N4 | start-up P4 | n/a: start-up is sdk, cli, images | - |
| N5 | warm and one edit P5 | n/a: owns none | - |
| N6 | CPU samples P6 | outputs `P6-samples`, the nine libs | Integrator |
| N7 | off-CPU P7 | outputs: `off_cpu_ns` at the walk points | Integrator |
| N8 | call time P8 | outputs: clock rows | Integrator |
| N9 | latency P9 | outputs: p50/p90/p99/max | Integrator |
| N10 | thread utilisation P11 | n/a: runs no workers of its own | - |
| N11 | start-up by crate P12 | outputs `P12-startup-ir` (zero-file run profile) | Integrator |
| N12 | instructions P13, G1, `PRICE_BY_CRATE=1` command | the price-root-split.py loop of section 5 | Integrator |
| N13 | inclusive instructions P14 | outputs `P14-inclusive` | Integrator |
| N14 | cache misses P15 | outputs `P15-cache-misses` | Integrator |
| N15 | branch misses P16 | outputs `P16-branch-misses` | Integrator |
| N16 | hardware counters P17 | outputs (`unsupported` on this host) | Integrator |
| N17 | peak RSS P18 | outputs `P18-peak-rss` | Integrator |
| N18 | peak heap P19 | outputs `P19-peak-heap`; peak cells | Integrator |
| N19 | heap at peak P20 | outputs `P20-heap-at-peak` | Integrator |
| N20 | allocator calls P21, G3 | outputs `P21-alloc-calls`; price-malloc-calls.py loop | Integrator |
| N21 | allocated bytes P22 | outputs `P22-alloc-bytes` | Integrator |
| N22 | allocations independent of N | `a_second_files_fill_allocates_no_column` (N and 4N files), all nine | Integrator |
| N23 | cell crossings P24 | `a_fill_crosses_once_per_column_and_never_per_row`, all nine | Integrator |
| N24 | retained bytes P25 | n/a: execute's | - |
| N25 | page faults P26 | outputs | Integrator |
| N26 | context switches P27 | outputs | Integrator |
| N27 | CPU migrations P28 | outputs | Integrator |
| N28 | syscalls by crate P29 | outputs `P29-syscalls` | Integrator |
| N29 | file bytes P30 | outputs `P30-io-bytes` (manifest reads) | Integrator |
| N30 | kept-store size P31 | n/a: the cache's | - |
| N31 | session counters P32 | n/a: feeds none | - |
| N32 | node counters P33 | n/a: counts no node runs | - |
| N33 | rows in and out P34 | outputs: elements written at the walk points (OWNS) | Integrator |
| N34 | outcomes P35 | the walk's and fill's answers are counted by ryo_language for all nine | Integrator |
| N35 | growth P36 | provider benches print the three growth measures at N and 4N | Integrator |
| N36 | micro-bench P37 | `provider` per crate: walk, fill per relation, project; python `fillers` | Builder (compiles), Integrator |
| N37 | per-rule compile times P38 | n/a: compiles no rules | - |
| N38 | binary size by crate P39 | outputs `P39-binary-bytes` | Integrator |
| N39 | compile time by crate P40 | outputs `P40-compile-s` | Integrator |
| N40 | tool: clock | outputs: clock rows at the walk points; none with `InstrumentsOff` | Integrator |
| N41 | tool: allocations | outputs: allocations rows | Integrator |
| N42 | tool: counts; `<lang>_enters_every_point` | tests/points.rs passes, all nine | Integrator |
| N43 | tool: trace | outputs: spans | Integrator |
| N44 | tool: instructions | outputs | Integrator |
| N45 | tool: samples | outputs: point markers | Integrator |
| N46 | tool: heap | outputs: heap rows | Integrator |
| N47 | tool: hardware | outputs (or `unsupported`) | Integrator |
| N48 | run counters read through the adapter only | n/a: reads none | - |
| N49 | every crossed constructor takes `I: Instruments` | every `linked` takes `I: ryo_language::Instruments` | Builder |
| N50 | typed points | static emitting-library literals on the POINTS line; shared operations retain language.* | Builder |
| N51 | no point in a per-element loop | NOT MEASURED AT A POINT lines | Builder |
| N52 | every part worth swapping is injected | SWAPPABLE PARTS lines | Builder |
| N53 | no engine crate names a real tool or times itself | no ryo_profile in any Cargo.toml; the `cargo tree` loop of section 5 | Integrator |
| N54 | zero cost off: product and gate pass `InstrumentsOff` | the `nm` loop (G4, G5) of section 5 | Integrator |
| N55 | per-step points have landing-gate lines | LANDING GATE lines, each per-file point | Builder |
| N56 | PROFILE item complete | `python3 $C/checks/profiling.py static languages` prints nothing | Builder |
| N57 | IMPORTS names measure (a language: `language`) | sheet IMPORTS `language` = MAY IMPORT | Builder |
| N58 | no withdrawn profiling design | profiling.py static | Builder |
| N59 | each crate in every per-crate measure's output | outputs prints no `MISSING` line for any of the nine | Integrator |

In the allocation target, call fixtures::allocation_samples with the selected kit. It creates one collector and
   passes a private baseline closure into allocations_of_linked. Use the same read_tree traversal with a discard
   writer in each parser adapter. Python uses read_file; Go selects modfile or Go source by path; TypeScript applies
   reading_of with its embedded stretches and dialect; JSON selects dialect(path); HTML, CSS and Markdown supply
   both bytes and path; Rust and TOML pass the bytes. Preserve original refusals and sample order.
   For restored TypeScript benches, wrap vue/svelte in NumberedWalk, open and consume all embedded relation rows
   with the lent file words. For each manifest fixture use contract::project_rows with all wanted and no files.
   Compose the postcard codec once in Python, Go, Rust and TypeScript; the file view lends it to Fillers::notes.

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | each of the nine crates compiles with every warning as an error | see B1 below | prints no FAIL line and no warning |
| B2 | every test that reaches no stub body passes | see B2 below | none ignored; each that panics at a stub's `todo!()` is listed by name as STUB-GAP in build-notes.md |
| B3 | each crate's public interface equals api.txt | see B3 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B4 | no SDK path, old macro, `ParseContract`, `NodeTableBuilder`, `FileWords`, `dyn Rows` or lint silencer is left (outside the source fixtures the tests read and the Clippy rule cases, which are text) | see B4 below | prints nothing |
| B5 | `walk()` is off the product surface | see B5 below | prints nothing |
| B6 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static languages` | prints nothing |

```bash
# B1: compile the nine crates with every warning as an error, against the stubs.
for L in css go html json markdown python rust toml typescript; do
  RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-$L --all-targets --all-features --offline || echo "FAIL $L"
done
# B2: run every test of the nine with the test-only fixtures.
for L in css go html json markdown python rust toml typescript; do
  cargo test -p idiomatic-sh-ryo-$L --features fixtures --no-fail-fast
done
# B3: list each built crate's public items and compare them with api.txt.
for L in css go html json markdown python rust toml typescript; do
  cargo public-api -p idiomatic-sh-ryo-$L --features fixtures -sss > /tmp/ryo_$L.api && \
    python3 $C/checks/listing-diff.py ryo_$L /tmp/ryo_$L.api
done
# B4: nothing of the SDK, the second contract, the old tree writer, the old words or a per-row dyn remains.
git grep -n -E 'ryo::languages|ryo::(fills|reads|link)!|ParseContract|NodeTableBuilder|FileWords|dyn (languages::)?Rows' \
  -- crates/ryo/crates/languages ':!crates/ryo/crates/languages/*/tests/fixtures' ':!crates/ryo/crates/languages/*/benchmarks/linters/*/rules'
# Scan attribute token trees including nested cfg_attr, across source, tests and benchmark targets.
{
  git ls-files -z -- 'crates/ryo/crates/languages/**/*.rs' ':!**/tests/fixtures/**' ':!**/benchmarks/linters/*/rules/**'
  git ls-files -z -- 'crates/ryo/crates/languages/*/tests/fixtures/**/expected.rs'
} | python3 "$C/languages/check-attributes.py"
# B5: no lib.rs offers walk() or walk_with_settings(), generic or not.
git grep -n -E 'pub fn walk(_with_settings)?(<|\()' -- 'crates/ryo/crates/languages/*/src/lib.rs'
```

For I11 the integration reference workspace uses build 139's implementation in all six cases. Use Go’s
2a207464c provider/bench.rs. For HTML, CSS, Markdown, JSON and TOML register each language’s
f4ae3bd802 benchmarks/provider/bench.rs on that implementation, adapting its read entry to Go’s pinned numbered
visit with all relations. Preserve each generated input, SIZE, worker count, timed operation and fastest-of-five
repetitions on both arms. Each bench prints a tab-separated P36 record with workload, tN/N, t4N/(4N) and
100*((t4N/(4N))/(tN/N)-1), in ns/element and percent. Keep the bench’s growth assertion on each run.
REFERENCE_MANIFEST is this reference workspace’s Cargo.toml and CANDIDATE_MANIFEST is the integration manifest.

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | each language's tests.tsv rows pass against the real crates | see I1 below | prints no FAIL line, none ignored |
| I2 | the allocation tests hold, each alone in its process | see I2 below | prints no FAIL line |
| I3 | the provider benches build (python and typescript build their workloads in the same target) | see I3 below | prints no FAIL line |
| I4 | each language depends on `ryo_language` alone | see I4 below | prints, for each L, `idiomatic-sh-ryo-$L` and `idiomatic-sh-ryo-language` only |
| I5 | `indent-region` and `mention` are python's and rust's own | see I5 below | prints nothing |
| I6 | findings identical to build 139 and the parity scores hold | `bash $P/landing/landing-gate.sh HEAD $TREE $IMAGES` | prints "step 1 exit 0" .. "step 5 exit 0" and exits 0 (step 1: Ruff 412/413 and 411/413 on dagster, Oxlint 2,644/2,687, Clippy 1,015/1,015, Tastemaker 294/294) |
| I7 | the Tastemaker entries of section 3 item 8 hold | `(cd crates/ryo && ../../target/release/tm check)` | exits 0 with no finding under crates/languages/ |
| I8 | instructions per language crate within +0.2% of build 139 (G1) | see I8 below | prints no BREACH line; every CRATE ryo_<language> line of at least 1% within +0.2% |
| I9 | allocator calls within +0.5% (G3) | see I9 below | one MALLOC line per project, delta at most +0.5%, no BREACH line |
| I10 | no test-only or profiling symbol in a default binary (G4, G5) | see I10 below | prints 0 five times |
| I11 | the provider benches grow linearly from N to 4N | see I11 below | all matched per-size timings pass and each workload passes its growth check |
| I12 | each crate is profiled through its bench | see I12 below | exits 0 and writes /tmp/ryo_<L>-profile/by-crate.json for each of the nine |
| I13 | every per-crate measure names each crate | see I13 below | prints nothing |

```bash
# I1: every test of the nine, with fixtures.
for L in css go html json markdown python rust toml typescript; do
  cargo test -p idiomatic-sh-ryo-$L --features fixtures || echo "FAIL $L"
done
# I2: the allocation test alone.
for L in css go html json markdown python rust toml typescript; do
  cargo test -p idiomatic-sh-ryo-$L --test allocation || echo "FAIL $L"
done
# I3: the provider benches compile.
for L in css go html json markdown python rust toml typescript; do
  cargo bench -p idiomatic-sh-ryo-$L --bench provider --no-run || echo "FAIL $L"
done
# I4: each crate's direct Ryo dependencies.
for L in css go html json markdown python rust toml typescript; do
  cargo tree -p idiomatic-sh-ryo-$L --edges normal --depth 1 --prefix none | grep '^idiomatic-sh-ryo' | sort -u
done
# I5: the engine names neither relation.
git grep -n -E 'IndentRegion|\bMention\b' -- crates/ryo/crates/domain crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src
# I8: instruction counts by crate on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py $TAG || echo "BREACH $p"
done
# I9: allocator calls per workload.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py $TAG $p || echo "BREACH $p"
done
# I10: no test-only or profiling symbol in the five default binaries.
for i in tm vec vec_ts vec_rust ryo; do
  nm --defined-only "$IMAGES/$i" | grep -cE 'profile_tools|RecordingInstruments|Crossings|CountingStore|dhat'
done
# I11: paired absolute cost and growth. Fail on missing, duplicate or slower measures.
for L in css go html json markdown toml; do
  set -o pipefail
  for arm in REFERENCE CANDIDATE; do
    key=${arm}_MANIFEST
    cargo bench --manifest-path "${!key}" -p idiomatic-sh-ryo-$L --bench provider -- --sample-count 3 |
      awk -F '\t' '$1=="P36" {print}' > "/tmp/$L.$arm" || exit 1
  done
  awk -F '\t' 'NF!=5 || $3<=0 || $4<=0 {bad=1}
    FILENAME==ARGV[1] {if (seen[$2]++) bad=1; n[$2]=$3; four[$2]=$4; next}
    (!($2 in n)) || matched[$2]++ || $3+0>n[$2]+0 || $4+0>four[$2]+0 {bad=1}
END {for (w in n) if (!(w in matched)) bad=1; exit (bad || !length(n))}' "/tmp/$L.REFERENCE" "/tmp/$L.CANDIDATE" ||
    exit 1
done
# I12: profile each language crate through its bench.
for L in css go html json markdown python rust toml typescript; do
  benchmark-collector profile "crate:ryo_$L" --by-crate --observers all --out "/tmp/ryo_$L-profile" || exit 1
  test -s "/tmp/ryo_$L-profile/by-crate.json" || exit 1
done
# I13: every per-crate measure names the crate.
for L in css go html json markdown python rust toml typescript; do
  python3 $C/checks/profiling.py outputs /tmp/ryo_$L-profile --crate ryo_$L || exit 1
done
```

The stub generator invokes `python_fixture_probes!()` for Python and `project_fixture_probe!` for Rust
and TypeScript so the all-target compile checks each package’s fixture exports.

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| keep `ParseContract` or a second walk |
| name the SDK or any Ryo crate but `ryo_language` |
| leave a `&mut dyn Rows` in a fill path |
| keep `walk()` on the product surface |
| carry a comment-only file or a module file of husks |
| leave a file named by its concept or over 400 lines (R1, R2) |
| change what any language fills: columns and rows stay as at the tip; the frozen routes prove it |
| restore an old-reader item test whose code is gone |
| read an environment variable to switch the routes kit (F11) or add a per-language cargo feature (F17) |
| use `Option` in a public signature, a bare primitive, or any allowance (`#[allow]`, `#[expect]`, allowlist) |
| time, count or trace anything outside the injected adapter; import `ryo_profile`; build an adapter or a tool inside a crate |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| touch any file outside the nine crate folders, the files moves.tsv names, and build-notes.md (BUILD.md section 7) |
| edit a contracts page: write a wrong instruction's fix in build-notes.md and carry on |
