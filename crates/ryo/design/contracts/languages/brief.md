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
Tastemaker, a benchmark, the lint images) reaches a language through `register(I, registrar)` or `linked(I)` (python
also offers
`linked_with_settings(PythonParserSettings, I)`), which hands back a `Result<ryo_language::LanguageConnection,
FixedNamesError>` (outbound/language decision 13) and passes the measuring adapter `I: ryo_language::Instruments` (a
`'static` trait, ledger L1) on to `link!`. A language depends on `ryo_language` alone (never the SDK) and composes its
own parser, manifest readers and notes codec inside `linked`. What each language fills does not change:
the same facts and rows as build 139.

Run the cargo checks from the integration workspace crates/ryo. Run I7 from the repository root.
Paths used below: $C, $S, $G and $P as BUILD.md "Paths" defines them (C =
/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts). E = /workspaces/ryo-poc-evidence/next. TREE = a
checkout of HEAD. IMAGES = the integration image directory. TAG = the integrator's
price-line-run.py tag. Set artifacts to the integration artifact directory used by benchmarks I18
(gate-nocopy.md G1 step 1). Revisions: tip = 2a207464c (build 139), main = f4ae3bd802, B133 = f0219b3b3.

| File | What it gives you |
|---|---|
| spec.md | what the crates are: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface: all listed public declarations |
| moves.tsv | every file to move, from where, and how it changes (1,597 rows, all 10,761 tip files under crates/ryo/languages) |
| tests.tsv | every test that must pass (413 rows) |
| sheet.md | the evidence: 5 the drafted interface, 5t files and Tastemaker, 5v call sites of the author library's named answers and provider-local fixture data, 5w enum variants, 5L the move of `indent-region` and `mention`, 5x every lint silencer of the moved code, 5r notes for other crates, 7 perf, 8 benchmarks, 9 checks, Profiling |
| fit.rs | provider entry points compiled with a local kit and registrar in each of the nine stubs |
| outbound/language/api.txt | the words a language writes |
| ../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../upgrades.md | The speed upgrades this crate carries are in `upgrades.md` §5 (namespace). §§2, 4 set binding ownership and §7 sets I001 parity. |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. Create the scratch directory with `scratch=$(mktemp -d)`. Copy the pinned lock with
   `git -C /workspaces/idiomatic-public-benchmark show "2a207464c:crates/ryo/Cargo.lock" > "$scratch/Cargo.lock"`.
2. `STUB_LOCK="$scratch/Cargo.lock" python3 "$C/checks/stub-workspace.py" "$C" "$scratch/out"`
3. Make each crate its own workspace root (empty `[workspace]`), `idiomatic-sh-ryo-language` an absolute path into
   `$scratch/out`, build 139's lock beside it, resolved offline. Use BUILD.md step 3's standalone workspace lint tables.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (1) | idiomatic-sh-ryo-language alone. Use its Instruments and production contracts. A private PointLog implements Instruments in each test target. |
| Dev | External dev crates include dhat, sha2, divan and Rust tempfile. Fill into target-local LocalColumns. Python and Rust lend &INDENT_REGION and &MENTION to named and compare the submitted columns. |
| Outside crates | each language's parser libraries at build 139's versions (its Cargo.toml at 2a207464c and build 139's lock), below; no SDK in any of them |

| Language | Outside crates |
|---|---|
| python | num-bigint, num-traits (R3, `as_conversions`), strum, serde, toml, pyproject-toml, pep508_rs, thiserror, postcard, ruff_python_parser, ruff_python_ast, ruff_text_size, unicode-properties |
| typescript | serde, postcard, serde_json, globset, thiserror, jsonc-parser, yaml_serde, strum, oxc_{allocator, ast, ast_visit, syntax, parser, span, semantic, cfg, regular_expression} |
| rust | thiserror, toml, serde, globset, rayon (its JobSchedulingPort, on the caller's pool), strum, cargo-platform, postcard, ra_ap_syntax, ra_ap_parser, unicode-ident, rustc-literal-escaper |
| go | postcard, serde, strum, thiserror, tree-sitter, tree-sitter-go |
| html | strum, swc_html_parser, swc_html_ast, swc_common, serde_json, swc_atoms |
| css | strum, cssparser |
| markdown | strum, pulldown-cmark |
| json | strum, jsonc-parser, serde_json |
| toml | strum, toml_parser, toml |

Decisions in force (spec.md section 10; DECISIONS.md 22.1 to 22.12):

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
| 10 | each test target owns its private helpers; the provider exports its production interface |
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
| S2 | public interface | `listing-diff.py ryo_<lang>` prints nothing for all nine (all listed public declarations) | the `cargo public-api` loop of section 5 | Builder |
| S3 | tests | tests.tsv, 413 rows: each language's rows pass, none ignored; the 2 Tastemaker rows pass at `tm check` | `cargo test -p idiomatic-sh-ryo-$L` | Builder (stub-free), Integrator |
| S4 | checklist | every applicable line of REVIEW-CHECKLIST.md A1-N59 PASS | section 4 | Builder, Integrator |
| S5 | same findings and parity | findings identical to build 139 on the 12 workloads; Ruff 12,770/13,167 overall; dagster 412/413 and 411/413, Oxlint 2,644/2,687, Clippy 1,015/1,015, Tastemaker 294/294 (parity suites: Ruff 12,770 cases, Oxlint 2,644, Clippy 1,015, unchanged) | landing-gate.sh step 1 | Integrator |
| S6 | frozen routes | each language's `tests/routes` counts and digests unchanged; rename only IndentRegion to indent-region and Mention to mention | `cargo test -p idiomatic-sh-ryo-$L` | Builder |
| S7 | G1 instructions, each language crate | every CRATE ryo_<lang> line of at least 1% of the total within +0.2% of build 139 (a smaller crate is judged inside the total) on fastapi, dagster, hono, ripgrep, root (Callgrind exclusive Ir, gate-nocopy.md:87) | the `price-root-split.py` loop of section 5 | Integrator |
| S8 | G1 program total | +0.2% or less on the same five | the same run | Integrator, gate |
| S9 | G3 allocator calls | one MALLOC line per project, delta +0.5% or less (gate-nocopy.md:89) | the `price-malloc-calls.py` loop of section 5 | Integrator |
| S10 | G4/G5/G6 | benchmarks I15 complete symbols and positive controls plus default install/dependencies | I10 | Integrator |
| S11 | bar cells: Ruff (dagster, Django, pandas, fastapi), Oxlint (hono, vite), Clippy (ripgrep, clap): CPU one worker, peak one worker, ten-worker wall | each cell `<= b139 x (1 + NF)` (table below) | gate-window.py, gate-compare.py | gate |
| S12 | Django instructions (perf row 39) | Callgrind total on Django at build 139's or better (fills intern in the file dictionary; the store's lent-column read translates through the word cache) | the price line on Django | gate |
| S13 | landing-gate lines (per-file points) | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; typescript also on hono, rust also on ripgrep; go, html, css, markdown, json, toml: their provider bench at N and 4N no worse than build 139's | section 3 item 6 | Integrator |
| S14 | Python namespace probes and I001 evaluation | Python one-worker CPU better than build 139 beyond NF; price the namespace and environment residual on fastapi; benchmarks holds I001’s 587 findings | upgrades §§5, 7 and gate-outcome §8.4 | gate |
| S15 | the move of `indent-region` to python and `mention` to rust | matched dagster one-worker suppression subtotal (once/file, per-rule and unused-directive costs), byte-equal findings, fresh NF, historical 2.651 s to 0.680 s; both mention replays (idiomatic-arch-digest-not-stamp-alone and idiomatic-arch-no-env-reads), manifests, receipts, unknowns and refusals identical per pass and CPU within matched NF | S5, S7 | Integrator |

Bar cells (gate-outcome.md:299-354; historical orientation only; use fresh paired reference medians and measured
self floors for S11):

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
   - External dev dependencies are dhat, sha2 and divan, plus Rust tempfile and Python serde_json where used.
     Use the normal language dependency without test code. Declare no Cargo features. The one Ryo dev dependency is
     `idiomatic-sh-ryo-language-test` (outbound/language spec.md 5.5), never on the IMPORTS line.
     All nine test their walk and project. Four read manifests; five check each unsupported manifest relation.
     Use a local zero-sized QuietKit for untimed assertions and allocation baselines, and PointLog for event checks.
   - Keep test-only modules private. A target that needs crate-private parser or project internals declares the
     same source modules by path at its crate root. Keep the original crate-relative imports. Its local fixtures
     module wires those internals for the allocation or provider bench. Targets that use only linked or register
     import their library normally. Shared target-local helpers live in src/fixtures and have crate visibility.
     The provider point test implements Instruments with PointLog. The column sink owns transferred vectors
     and counts take/column. For allocation tests take pops a spare vector and reset returns cleared columns to
     the pool between files. The manifest bench consumes each typed row and records each partial cause,
     missing kind and file identity.
   - `[lints] workspace = true`: build 139's lint tables, no rule excused (R3).
   - `[[test]] name = "allocation"` restored; `[[bench]] name = "provider"`, `harness = false` (python and typescript
     build their performance workloads in the same target).
   - Register points in all nine manifests and growth in the eight with tests/growth.rs. Verify their cases with
     cargo test --test points -- --list and the corresponding growth target.
   - Each crate's `tastemaker.toml`: `contracts = ["ryo_language::*"]`.
   The tree, the same shape in all nine (every destination is in moves.tsv, one row per file):

   ```text
   idiomatic-sh-ryo-<lang>/
   ├── Cargo.toml                      # manifest: ryo_language alone among Ryo crates, the parser libraries; local test support
   ├── tastemaker.toml                 # `contracts = ["ryo_language::*"]`
   ├── benchmarks/                      # the crate's benchmarks; never built into the product
   │   └── provider/                    # the provider bench, restored in all nine
   │       └── bench.rs                # the provider bench: walk, fill per relation, project, at N and 4N
   ├── tests/                          # integration tests
   │   ├── allocation.rs               # the local allocation comparison against the parser alone (dhat), per-column crossing, steady fill
   │   ├── growth.rs                   # growth_harness_holds (the eight without python's harness)
   │   ├── points.rs                   # <lang>_enters_every_point
   │   ├── numbered.rs                 # the numbered visit
   │   ├── conformance/                # rows against the hand-written fixtures
   │   ├── routes/                     # the frozen tables
   │   └── fixtures/                   # the source files the tests read
   └── src/                            # the crate's code
       ├── lib.rs                      # linked; `#[cfg(test)] mod fixtures;` `#[cfg(test)] mod cases;`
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
       │       │   ├── fixtures.rs     # module file: `mod behavior_test;`
       │       │   └── fixtures/        # private tests of the implementation above
       │       │       └── behavior_test.rs # walk_behavior checks recognition, refusals and fills
       │       ├── project.rs          # module file of the project reader (python, typescript, rust, go)
       │       └── project/             # the project reader: manifests, repository-wide facts
       │           ├── use_case.rs     # the ProjectUseCase impl (python also service.rs)
       │           ├── fixtures.rs     # module file: `mod behavior_test;` (python, typescript, rust, go)
       │           └── fixtures/        # private tests of the implementation above
       │               └── behavior_test.rs # project_behavior checks empty and populated projects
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
       ├── fixtures.rs                 # private test support
       └── fixtures/                   # the fixture modules (*.rs; python's walking/visit.rs, R2; typescript's contracts.rs)
           └── relations/              # <relation>.rs: one `include!` of its expected.rs each (R3, inline_modules)
   ```

   Every `<dir>.rs` beside its directory holds only `mod` lines, given on its moves.tsv row. No file named by its
      concept
   (R1) and none over 400 lines (R2), item 2.

2. MOVE THE CODE (moves.tsv, 1,597 rows, covering all 10,761 tip files under crates/ryo/languages)

   For the B133 adapter suites restate each provider’s historical syntax cases beside the adapter under test.
   table_of uses the case adapter, file kind count and production writer. Walk positions in preorder, decode each
   kind and original byte span. Compare the adapter’s ordered elements, error recovery,
   diagnostics and pinned dumps with that case's B133 expectations.

   Counts: 653 path-only, 408 rewritten, 152 left-behind, 319 signature, 24 restored-main, 15 restored-133.

   | Language | Rows | path-only | signature | rewritten | restored-main | restored-133 | left-behind |
   |---|---|---|---|---|---|---|---|
   | python | 72 | 27 | 12 | 56 | 2 | 7 | 92 |
   | rust | 78 | 7 | 7 | 29 | 2 | 2 | 12 |
   | go | 27 | 5 | 7 | 28 | 1 | 1 | 4 |
   | typescript | 36 | 6 | 7 | 20 | 5 | 2 | 21 |
   | toml | 6 | 7 | 7 | 10 | 2 | 3 | 10 |
   | markdown | 8 | 8 | 7 | 11 | 2 | 0 | 2 |
   | json | 7 | 8 | 7 | 11 | 2 | 0 | 3 |
   | css | 9 | 7 | 7 | 10 | 2 | 0 | 2 |
   | html | 8 | 8 | 7 | 11 | 2 | 0 | 2 |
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
   | every file that writes `&mut dyn Rows`, names NodeTable/NodeTableBuilder/node_table::, FileWords/facts::text/facts::fixed, an Option answer of the author library, or ParseUseCase/parse_engine | as its row | signature | the reason on its row (generic `Rows`, the tree's writer, the per-file dictionary over the fixed language vocabulary, cleared between files, with store-side translation on lent-column reads, the named answers of sheet 5v) |
   | src/fixtures/contracts.rs (go, rust, python); python walking.rs, configuration.rs, grown.rs | as its row | signature | `fixtures::walk()` replaces `fixtures::contracts::parse()`; the provider targets compile Python’s selection, input and walking helpers privately |
   | main typescript src/fixtures/contracts.rs | as its row | restored-main | `vue`, `svelte` (walks) and `bun`, `npm`, `pnpm`, `tsconfig` (project readers), each taking the kit, for the two restored workloads |
   | python src/inbound/contracts/walk/fillers.rs and the other eight walk services; python domain/rendering/** | as its row | signature | `render` answers one scalar outcome (decision 22.9); the other seven drop the `indent_region`/`mention` absence arms |
   | tests/conformance.rs, tests/routes.rs (all nine) | as its row | signature | the provider compares its own expected rows and frozen digests with a local sink; `linked(QuietKit)?` |
   | new: lib_test.rs, walk/fixtures{.rs,/behavior_test.rs}, project/fixtures{.rs,/behavior_test.rs}, tests/points.rs, tests/growth.rs | as its row | rewritten | the new tests of item 5, each file on its own row |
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

   The left-behind rows, each with its reason on its row. Four rules apply to every row:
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
   minor match. Run Clippy on all targets with all targets and warnings denied.
   - R4: an author-library free function a moved file calls (`languages::intern_derived(..)`, `languages::fixed(..)` and
     the other functions of outbound/language's section 6) is a method of its concept's unit service:
     `SymbolTableService.intern_derived(..)` with `use ryo_language::SymbolTable as _`, made by `Default`; this holds on
     every path-only row whose note says "paths become ryo_language".

3. MATCH THE INTERFACE (api.txt, all listed public declarations; USE CASES none, PORTS none)

   | Crate | Lines | Public items |
   |---|---|---|
   | all nine | two factories | linked and register |
   | Python | two configured factories and their arguments | linked_with_settings, register_with_settings, PythonParserSettings::new and PythonTargetVersion |
   | Python, Rust, TypeScript | one enum and conversion each | the benchmark harness consumes their typed points |

   Each language implements `WalkUseCase` and `ProjectUseCase` by their full paths, privately, with no default bodies to
   inherit; it implements `IdentifierTest`, `FillItem`, `KeyedFillItem`, `ManifestItem`, `declared::Manifest`; it
   keeps expected rows private in each test and calls the author library's services (`Builders`,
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
   | python, inside `linked` | `ProjectContract::new(env)`: manifest readers, notes codec, module context; a clone of the kit for its manifest and context points | itself |
   | rust, inside `linked` | `ProjectContract::new(env)`: its job scheduler on the caller's pool; a clone of the kit for its spread point | itself |
   | `fixtures::walk<I>(I)`, python `walk_with_settings`, python `contracts::*<I>(I)`, rust `contracts::project<I>(I)` | private adapter | tests and provider benches |

   `I` is generic, never `dyn`. No row-at-a-time indirect call: the 45 hand-written `&mut dyn Rows` lines become
      generic.

   Never built or reached for inside a language: the SDK, the linter or the query engine; any Ryo crate but
   `ryo_language`; a store, dictionary or tree other than the ones `ryo_language` lends per file; a clock, allocator
   counter, tracing span or measuring adapter; a global or static, but python's process-wide name tables and per-thread
   scratch, kept as build 139 (decision 22.7).

   No flags. The nine providers declare no Cargo features. No
   environment read, no mode or boolean argument that picks an algorithm, no `cfg` switch beyond `test`.

   | Build 139 flag or switch | What replaces it |
   |---|---|
   | F11: route snapshot inputs | The provider verifies its own frozen routes. Each provider’s private recorder takes explicit roots, corpus name and reason and writes the snapshot. |
   | F17: the cli's nine per-language cargo features | the `ryo` composition passes all nine `linked(..)` connections (edges/cli) |
   | `ParseContract`, a second walk beside the walk | one walk, one project reader |
   | `walk()` on the product surface | `fixtures::walk()` inside the private test target |
   | python's `uses_project` answered `true` by the parse copy, `false` by the walk | the walk answers `true` (perf row 4) |

   Kept as data, not switches: `PythonParserSettings` and `PythonTargetVersion` (the language's configuration handed to
      its
   constructor, spec.md section 9). Measuring: item 6. Default compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 413 rows: 251 carried, 83 restated, 79 new)

   Every real `#[test]` at the tip is carried (the sheet's 500 counted 208 `#[test]` lines in rust's source fixtures,
   text the rust language reads, not tests).

   | Language | Carried | Restated | New | Coverage |
   |---|---|---|---|---|
   | python | 72 | 27 | 11 | conformance (52 fixtures), routes, domain 40, manifests 7, manifest readers (pep621, pip, pipenv, poetry, uv), notes, module context, brace/format grammars, configuration, Ruff and ryoql-fragment case suites |
   | typescript | 36 | 6 | 7 | conformance (35), routes, domain 9, manifests 6, manifest readers (bun, npm, pnpm, tsconfig), embedded (svelte, vue), notes, the Oxlint case suite |
   | rust | 78 | 7 | 7 | conformance (25), routes, domain 52, walk 2, project 2, manifest, notes, pattern matching, repository, conditions, job scheduling, consulted, the Clippy case suite |
   | go | 27 | 5 | 7 | conformance (23), routes, domain 13, manifests 6, gomod reader, notes |
   | html | 8 | 8 | 7 | conformance (12), routes, domain 5, syntax adapter 2, project |
   | css | 9 | 7 | 7 | conformance (10), routes, domain 5, syntax adapter 3, project |
   | markdown | 8 | 8 | 7 | conformance (12), routes, domain 4, syntax adapter 3, project |
   | json | 7 | 8 | 7 | conformance (11), routes, domain 4, syntax adapter 2, project |
   | toml | 6 | 7 | 7 | conformance (11), routes, domain 4, syntax adapter, project |
   | Tastemaker | 0 | 0 | 2 | `tastemaker: idiomatic.ryo/language (one way in)`, `tastemaker: language-dependencies` |

   The remaining new ledger row records the B1 and B4 workspace lint checks.

   The new tests, by name:

   | Test | Proves | carried / restated / new |
   |---|---|---|
   | `walk_behavior` (walk/fixtures/behavior_test.rs), all nine | directly exercise the provider’s walk with QuietKit; a fill under `Demand::Columns` or `Exists` writes every column of every row (ledger L59) | new |
   | `linked_links_the_language` (src/lib_test.rs), all nine | `linked(QuietKit)` answers the language; every public item reached from the unit-test build (R3) | new |
   | `project_behavior` (four manifest readers in project/fixtures/behavior_test.rs, five other providers in lib_test.rs) | empty projects in all nine, populated manifests and file-specific partials in the four readers, exact absent reasons in the five others | new |
   | `a_fill_crosses_once_per_column_and_never_per_row` (tests/allocation.rs), all nine | no per-row crossing (N23) | new |
   | `a_second_files_fill_allocates_no_column` (tests/allocation.rs, N and 4N files), all nine | steady-state fill (N22) | new |
   | `growth_harness_holds` (tests/growth.rs): the eight that lack python's harness | growth | new |
   | `<lang>_enters_every_point` (tests/points.rs, `PointLog::default()`), all nine | matched events and row totals for this provider’s declared points (N42) | new |
   | `python_walk_answers_uses_project` (walk/use_case_test.rs) | python uses the project (perf row 4) | new |
   | `contract_checks` (walk/use_case_test.rs), all nine | one `ryo_language_test::connection_cases!(crate::linked(QuietKit).expect("fixed names"), <samples>)` runs the 13 shared checks of spec.md 5.5 on the language's own samples; `use_case_test.rs` builds the (path, bytes) list `<samples>` itself from its tests/fixtures source files, with no new module or public name; css, html, json and markdown keep their `the_linked_provider_hands_the_engine_its_numbered_visit` row beside it | new |

   The restated tests, by name:

   | Language | Tests |
   |---|---|
   | all nine | `paired allocation comparison` (tests/allocation.rs, restored from main: each sample's walk against the parser library alone, both counted through `dhat`); the numbered visit (tests/numbered.rs: `main`, python `a_python_file_is_lent_numbered`, toml `a_toml_file_is_lent_numbered`) |
   | css, html, json, markdown | `the_kind_count_is_the_count_of_the_languages_kinds`, `the_walk_names_each_kind_and_each_field_at_its_code` (walk/use_case_test.rs) |
   | html, json, markdown, toml, go, typescript, rust, python | the B133 syntax adapter `succeeds` rows (swc_html_parser, jsonc_parser, pulldown_cmark walk_test, toml_parser adapter_test and walk_test, tree_sitter_go, oxc_parser, ra_ap_syntax, ruff_python_parser and its annotation, declaration, future (+ `uninitialized_locals_have_no_outer_use`), lexical, options, scopes services); rust, toml, typescript `fake_test` `succeeds` |
   | python | `indent_region: region columns preserve identities and byte coordinates`; key_facts, shape_facts, model names `succeeds`; manifests analyzed_source, project_namespace_membership `succeeds`, `each_import_of_a_module_of_the_repository_is_a_row_to_its_file`; `a_file_read_alone_has_the_rows_it_has_in_the_whole_request`; `the_python_files_are_examined_when_a_relation_of_the_links_is_asked_for`; walk `succeeds`, `refuses`, and the groups `absent`, `fixed`, `growth`, `keys` (`use_case_test/<group>/test.rs`) |
   | rust | `mention: a_row_is_5_numbers_in_column_order` |

   The indent_region and mention cases pass &INDENT_REGION or &MENTION and their local sink to FactSource::named.
      Check each status and compare cells in the submitted columns with the rows in expected.rs.

6. PROFILE
   TAKES INSTRUMENTS: `ryo_css::linked`, `ryo_go::linked`, `ryo_html::linked`, `ryo_json::linked`,
      `ryo_markdown::linked`,
      `ryo_python::linked`, `ryo_rust::linked`, `ryo_toml::linked`, `ryo_typescript::linked`, each `I:
         ryo_language::Instruments`
      (generic, never dyn); the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate
         images)
   POINTS: each library converts its own measurement points to ryo_language::PointName in types.rs.
      The benchmark packs use the Python, Rust and TypeScript enums. The other six are private.
      Tests drive the provider and compare literal PointNames through a local Instruments implementation.
      python `python.walk.syntax`, `python.walk.model` (per file), `python.project.manifest`,
         `python.project.context` (per run);
      typescript `typescript.walk.recognize`, `typescript.walk.syntax` (per file);
      rust `rust.walk.syntax`, `rust.walk.tree` (per file), `rust.project.spread` (per run);
      go `go.walk.syntax`, `go.walk.tree` (per file);
      html, css, markdown, json, toml `<library>.walk.syntax` (per file);
      all nine `<library>.walk.finished` around `FileTreeWriter::finished` (per file)
   Drive a separate project operation for Python and Rust. Compare each provider point’s paired events and row totals
   with the hand-counted fixture for that operation.
   NOT MEASURED AT A POINT: per element or row, measured out of process by crate:
      all nine: each tree element written inside the syntax adapter: none: per-element
      all nine: one `Fillers::<relation>` row written: none: per-row
      all nine: recognising a path (`recognizes`): none: per-element
      python crate: one file's note decoded: none: per-element
      rust crate: one project job: none: per-element
   SWAPPABLE PARTS: all nine: the parser library (syntax port), built in `linked` and held in `WalkPorts` (one `dyn`
      call per file);
      python crate: module context, manifest readers, notes codec, through `ProjectContract::new(env)` inside `linked`;
      rust crate: the job scheduler, through `ProjectContract::new(env)` inside `linked`
         (scheduler decision 16.5)
   OWNS: P34 rows in and out (the elements written at the walk points), P36 growth (the provider benches)
   BENCH: benchmarks/provider/bench.rs, `[[bench]] name = "provider"`, at N and 4N files.
      Run the registered walk, fill and project fixtures through linked with QuietKit.
      Each operation prints ns-per-element, ns-per-element-4n and growth-percent.
      provider::generated_every_relation retains the empty-visitor walk. Register fill and project separately.
      fill visits matching files and consumes each supported relation. project resolves the linked reader’s matching
      manifest set (empty for the five no-manifest providers). Black-box counts and resolution. Use fixed bytes/file
      at N and 4N files, lock each operation’s three growth measures under performance/<crate>.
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
   MAY IMPORT: language (ryo_language) only. The tests implement Instruments privately and compare their own events.
   DONE WHEN: B6, I11, I12, I13, I14

7. HOLD THE PERFORMANCE

   | Perf gain | Where | Depends on |
   |---|---|---|
   | upgrades §5 | Python classify skips the five child probes only for an Absent parent per root; Unknown is probed | fastapi one-worker CPU better than the fresh reference beyond NF; price 693.3 M Ir in 1,586,312 environment calls and +154.0 M namespace Ir against the control; target zero environment Ir and report the measured remainder |
   | row 3: a loss build 139 carries (the I001 cost; open ryo-fmx3.1.16.13) | python's fills | benchmarks rewrites I001: fastapi 1,354 M to 413 M Ir above F631, 587 byte-equal findings, one worker 0.455 s to 0.22 s; keep general whole fills (outbound/language decision 12, M49): `FactSource::fill(.., &Demand, ..)`; `FillItem::fill(file, words, rows)` takes no demand |
   | row 4: the project environment only for a language that uses it | python's walk answers `uses_project` `true` | the walk's metadata |
   | row 5: the nine on the numbered column visit | each walk, wrapped once by `link!` in `NumberedWalk` | `WalkUseCase`; generic `Rows` |
   | row 12: fill on first use, per relation | each `Fillers::<relation>` called at most once per relation per file | `FactSource::fill` |
   | row 24: one provider call per file | each language's `Fillers::File` view, built once per file, lent to every fill | `FileTree` is `Sync` |
   | rows 31 and 44: python's binding and name fills; one parse per file | python `domain/binding_facts`, helpers made generic | generic `Rows` |
   | row 33: child ids placed by parent; one-pass walker | python `adapters/ruff_python_parser/writer/service.rs` through `FileTreeWriter`'s inherent calls (`set_syntax_acceptance`, `diagnose_with_metadata`, `embed`), never `dyn` | the tree's writer |
   | row 39: native reads as columns; texts to symbol ids (one `Dictionary`) | fills intern in the file dictionary; the store's lent-column read translates through the word cache | Django instructions at build 139's or better |
   | row 45: 21 rules as per-candidate checks | rule text in python/benchmarks/linters/ruff/rules/ | untouched |

   Conformance and frozen route cases own their buffers. LocalColumns receives named and catalog fills by column.
   The provider's snapshot executable writes corpus records using the original SHA-256 row encoding and ordering.
   Folder names match catalog spellings or normalized language declarations.
   Decode the local sink into schema order and compare with each provider’s own expected cells and source spans.
   Require positive fixtures for spelled words. Generic catalog helpers carry the bound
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
   | G4, G5 | I10 complete symbol tables and metered twins | tm vec vec_ts vec_rust ryo |
   | CPU, peak, ten-worker wall | the gate's gate-window.py and gate-compare.py (gate-outcome.md:71-78) | the eight benches |
   | growth, landing gate for the six without a bench workload | `cargo bench ... --bench provider -- --sample-count 3` | each provider bench at N and 4N |

   The benchmarks that prove it:

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | each language's provider bench (`benchmarks/provider/bench.rs`, restored in eight, go's re-pointed; python `fillers`, `manifest_reading`; typescript `embedded`, `manifest_reading`) | parse, walk, fill, project cost per language; linear growth; builds and prints the three growth measures per bench, no FAIL line | I3 and I11 | Builder compiles (`cargo check --all-targets`), Integrator runs |
   | Ruff (python/benchmarks/linters/ruff), Oxlint (typescript/..), Clippy (rust/..) parity | every rule gives the same answers (what each language fills is unchanged): Ruff 12,770/13,167 overall; dagster 412/413 and 411/413, Oxlint 2,644/2,687, Clippy 1,015/1,015, Tastemaker 294/294 | landing-gate.sh step 1; `python3 $E/build/one-engine/scripts/three-scores.py` | Integrator, gate |
   | 12-workload findings (short-check.sh) | findings identical to build 139; exits 0, every step PASS | landing-gate.sh step 1; `bash $E/build/ports/short-check.sh HEAD --images $IMAGES` | Integrator per layer, gate |
   | bar-table window (gate-window.py over the lint images) | CPU, peak, ten-worker wall of the Ruff, Oxlint, Clippy benches; exit 0, no cell FAILs | BUILD.md §2 quoted gate-window and gate-compare commands | gate |
   | price-line instructions by crate | G1 per language crate, the landing-gate lines; no BREACH line | the `price-root-split.py` loop of section 5 | Integrator |
   | price-malloc-calls | G3; no BREACH line | the `price-malloc-calls.py` loop of section 5 | Integrator |
   | allocation tests | per-column crossing, steady-state fill, `the local allocation comparison`; no FAIL line | I2 | Integrator |
   | conformance and frozen routes | the rows each language produces equal the hand-written fixtures and the frozen tables | `cargo test -p idiomatic-sh-ryo-$L` | Builder (stub-free), Integrator |
   | Tastemaker replay image (`tm --tm-batch`) | the Tastemaker workload links all nine through the new SDK, at build 139 within its floor (floor measured first) | the gate window | gate |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `idiomatic.ryo/language@0.5.1` per crate (`crates/languages/idiomatic-sh-ryo-{lang}`) | its walk and project use cases |
   | One composed language placement for each of the nine | tm-entries.md, the languages block |
   | `internal-package-allowlist` over `crates/languages/*/Cargo.toml` | `allowed-packages = ["idiomatic-sh-ryo-language"]` (V89) |
   | `idiomatic.ryo/provider-imports` | allows `ryo_language::*` (V90) |
   | `collection-members` | `ryo_language::FillItem` (relations, links) and `ManifestItem` (manifests) (V91) |
   | `item-contract`, `item-fixtures`, `absence-cites-the-standard` | re-pointed to `crates/languages/` |
   | each crate's own `tastemaker.toml` | `no-library-types-at-boundary` with `contracts = ["ryo_language::*"]`; `source-import-allowlist` and `client-at-adapter` unchanged |
   | `language-depends-on-ryo-only` 0.3.0; `test-only-features`; `no-language-names` | the allowlist names the language crate; `test-only-features` checks the nine manifests; `no-language-names` re-pointed |

## 4. Checklist

"outputs" means the I13 joined source profiles and real-tool captures for the applicable library.
   (Integrator).
Lines marked n/a: profiling.md section 3 gives `n` for the nine (L9).

| Line | Check | Pass condition and how to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | USE CASES none, PORTS none, FACTORIES, NO LONGER PUBLIC | Builder |
| A2 | use cases are traits named like their directory; nothing else public but reachable types | no use case of its own; implements outbound/language's two privately | Builder |
| A3 | each port declared by the crate that uses it | each language owns its private syntax, manifest and codec ports | Builder |
| A4 | everything an implementer needs is public | B1 compiles each provider’s public factories with a local kit and registrar | Builder |
| A5 | everything else private, reasons listed | api.txt NO LONGER PUBLIC | Builder |
| A6 | one factory per adapter, only edges call them | `linked` per crate; python's `linked_with_settings` builds the same connection with the Ruff bench's setting | Integrator |
| A7 | public API equals api.txt line for line | the `cargo public-api` + `listing-diff.py ryo_$L` loop prints nothing | Builder |
| B1 | no public `Option` | `python3 $C/checks/check-plain.py` prints nothing for languages | Builder |
| B2 | no bare primitives in public signatures | check-plain.py; fixtures named (sheet 5v local fixture data) | Builder |
| B3 | one definition per concept | `python3 $C/checks/check-types.py` | Builder |
| B4 | every enum lists variants, every struct fields | compiles against api.txt; sheet 5w | Builder |
| B5 | no layout word in a signature | only `LanguageConnection` and python's settings | Builder |
| C1 | long-lived dependencies through `new` | the adapter through `linked`; each language composes its own adapters there | Builder |
| C2 | no store type in a method | `python3 $C/checks/check-di.py` prints nothing | Builder |
| C3 | methods take only what they act on | factories only | Builder |
| C4 | injected types generic; env trait past three deps | private Python and Rust ProjectEnv with associated concrete dependencies | Builder |
| C5 | `dyn` only once per call or file | one `dyn` per file (syntax port); none per row once `Rows` is generic | Builder |
| C6 | only edges name concrete implementations | `linked` called by edges, benchmarks and Tastemaker only | Integrator (`tm check`) |
| C7 | a fixture implements each port in a few lines; a fake drives a test | the syntax fakes (`fake_test`), the provider’s walk and project tests | Builder |
| D1 | spec matches namespace | Ryo `language` spec 0.5.1 per crate | Integrator (`tm check`) |
| D2 | every file a concept dir plus primitive name | `python3 $C/checks/check-files.py $C` prints nothing; R1 | Builder |
| D3 | behaviour one trait in interface.rs, impl in service.rs, no I/O in domain | private concept trait in interface.rs and static implementation in service.rs; I/O in adapters | Builder |
| D4 | no file over the length rule, no catch-all names | R2 splits the seven files over 400 lines | Integrator (`tm check`) |
| D5 | imports only what directions allow | `python3 $C/checks/check-graph.py`; IMPORTS `language` = MAY IMPORT | Builder |
| E1 | no open tm-entries.md section 5.15 row | V89, V90, V91, V92 FIXED | Builder |
| E2 | crate and spec entries exist at the new path | section 3 item 8 entries; `tm check` | Integrator |
| E3 | rules hard-coding old paths have new versions | `no-language-names`, the language spec 0.5.1, `language-depends-on-ryo-only` 0.3.0 | Builder |
| E4 | new rules relied on are drafted | tm-entries.md languages block and section 10 | Builder |
| F1 | every live gain names a listing item | section 3 item 7 table (rows 3, 4, 5, 12, 24, 31, 33, 39, 44, 45) | Builder |
| F2 | hot data stays in the store | columns cross whole | Builder |
| F3 | allocation tests where hot data is touched | allocation, steady fill, per-column crossing in all nine | Integrator |
| F4 | PERF names cells, bar rule, G1, improvements | S14 and the Python one-worker namespace gate | Builder |
| G1 | benchmarks reaching the crates still build | the `cargo bench ... --bench provider --no-run` loop; the Ruff bench's settings paths (sheet 5r item 1) | Integrator |
| G2 | stderr keys and events the gate reads still produced | none are the languages' (sheet 8 G2 line) | Integrator |
| H1 | "Owns" is one thing | one language per crate | Builder |
| H3 | standalone crate | B1 compiles each provider alone. B2 runs its own walk and project tests with local events, rows and expected data | Builder |
| H4 | minimal surface | verify the visibility inventory in sheet 5d and B3 against the edge and benchmark call sites | Builder |
| H2 | each lever changeable inside one crate | row 3's fix, rows 31, 33, 44's python halves, row 45 | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 $C/checks/check-workorders.py $C` prints nothing for languages | Builder |
| I2 | moves.tsv covers every file | `python3 $C/checks/coverage.py` 0 failures (all 10,761 tip files) | Builder |
| I3 | tests.tsv carries every old test or says why | section 3 item 5 | Builder |
| I4 | DONE WHEN commands run as written, results stated | section 5; `$C`, `$E`, `$TREE`, `$IMAGES`, `$TAG` defined at the top | Builder |
| I5 | contracts compile together | stub workspace `cargo check` 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `python3 $C/checks/check-quotes.py` | Builder |
| J2 | no trait without a fate | `python3 $C/checks/check-ledger.py` | Builder |
| J3 | spec matches listing | spec.md section 5 against api.txt | Builder |
| K1 | dataflow.dot nodes match listing | each language's linked and register factories | Builder |
| K2 | dataflow.py passes | `python3 $C/checks/dataflow.py` 0 failures | Builder |
| K3 | composition probe type-checks | B1 compiles linked and register for all nine providers with warnings denied | Builder |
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
| N6 | CPU samples P6 | I13: positive attributed P6 on each exercising workload, own provider bench for bench-only libraries | Integrator |
| N7 | off-CPU P7 | outputs: `off_cpu_ns` at the walk points | Integrator |
| N8 | call time P8 | outputs: clock rows | Integrator |
| N9 | latency P9 | outputs: p50/p90/p99/max | Integrator |
| N10 | thread utilisation P11 | n/a: runs no workers of its own | - |
| N11 | start-up by crate P12 | outputs `P12-startup-ir` (zero-file run profile) | Integrator |
| N12 | instructions P13, G1, `PRICE_BY_CRATE=1` command | the price-root-split.py loop of section 5 | Integrator |
| N13 | inclusive instructions P14 | outputs `P14-inclusive` | Integrator |
| N14 | cache misses P15 | outputs `P15-cache-misses` | Integrator |
| N15 | branch misses P16 | outputs `P16-branch-misses` | Integrator |
| N16 | hardware counters P17 | I13 rejects unsupported matrix hardware; I14 checks the raw point capture | Integrator |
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
| N34 | outcomes P35 | I13–I15: reconcile provider outcomes by entered point and library against local expected answers | Integrator |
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
| N47 | tool: hardware | I14 requires raw counters for the measured run | Integrator |
| N48 | run counters read through the adapter only | n/a: reads none | - |
| N49 | every crossed constructor takes `I: Instruments` | every `linked` takes `I: ryo_language::Instruments` | Builder |
| N50 | typed points | static emitting-library literals on the POINTS line; shared operations retain language.* | Builder |
| N51 | no point in a per-element loop | NOT MEASURED AT A POINT lines | Builder |
| N52 | every part worth swapping is injected | SWAPPABLE PARTS lines | Builder |
| N53 | no engine crate names a real tool or times itself | no ryo_profile in any Cargo.toml; the `cargo tree` loop of section 5 | Integrator |
| N54 | zero cost off: product and gate pass `InstrumentsOff` | I10 with metered controls and G6 | Integrator |
| N55 | per-step points have landing-gate lines | LANDING GATE lines, each per-file point | Builder |
| N56 | PROFILE item complete | `python3 $C/checks/profiling.py static languages` prints nothing | Builder |
| N57 | IMPORTS names measure (a language: `language`) | sheet IMPORTS `language` = MAY IMPORT | Builder |
| N58 | no withdrawn profiling design | profiling.py static | Builder |
| N59 | each crate in every per-crate measure's output | outputs prints no `MISSING` line for any of the nine | Integrator |
| K4 | fit probes exercise the moved calls | B1 compiles both configured Python factories with a module-level Py310 setting and each public provider point conversion | Builder |

In the allocation target, call fixtures::allocation_samples with the selected kit. Pass its private baseline closure
   to the local paired measurement. Use the same read_tree traversal with a discard
   writer in each parser adapter. Python restores the fork read_file and its fixture-only SyntaxPort::read, passing
   source_kind(file.path), file.bytes and the callback’s local discard writer. Run the configured Ruff parse,
   lossless visit, diagnostics, annotation callbacks and boxed parse handoff inside that window.
   The local writer keeps acceptance, runs each embedded visitor with its logical bytes and drops the boxed parse.
   Go selects modfile or Go source by path; TypeScript applies
   reading_of with its embedded stretches and dialect; JSON selects dialect(path); HTML, CSS and Markdown supply
   both bytes and path; Rust and TOML pass the bytes. Preserve original refusals and sample order.
   For Vue and Svelte use the local whole-file visit on each component and verify per-relation counts outside timing.
   For each manifest fixture call connection.project().project with all wanted and no files.
   Compose the postcard codec once in Python, Go, Rust and TypeScript; the file view lends it to Fillers::notes.

Each Python or Rust ProjectContract holds one private generic ProjectEnv supplied to new. Python supplies associated
types and borrowed accessors for the reader factory, module context, notes codec and instruments. Build readers
from the current request’s manifests inside resolve. Rust supplies manifest, repository factory, glob, scheduler,
conditions, notes and instruments through its environment. Schedule project jobs on the caller’s pool.
The SDK and CLI call register (Python also register_with_settings) with their typed scan registrar. The registration
arm of link! checks fixed names once and gives the concrete NumberedWalk and linked project to that registrar.
Each worker opens its typed reader once. FileVisit::visit and NumberedConsumer::consume preserve the concrete F
through the render loop. linked selects the ordinary connection registrar for fixture and metadata callers.
Named reads take the ordered schema slice and matching sinks, intern into named_words and return a status per schema.
Check fixed handles against vocabulary.fixed. Use Dictionary::intern and Lookup::text with TextId on the file layer.
Project readers return each consulted path with its original read fingerprint or Missing and retain entry kinds
separately.
Rust SyntaxWalk accepts SourceText and a mutable concrete Tee holding the tape and TableBuilder at its one erased entry.
The fake and parser use that same port. Traverse through the concrete Tee and replay the tape into FileTreeWriter.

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
| B7 | each of the nine runs the shared contract checks (spec.md 5.5) | see B7 below | `connection_cases!` passes for every implementer named in 5.5: all 13 checks in each of the nine, none ignored |

```bash
# B1: compile the nine crates with every warning as an error, against the stubs.
for L in css go html json markdown python rust toml typescript; do
  RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-$L --all-targets --all-features --offline || exit 1
done
# B2: verify that each implemented suite is registered, then run each provider’s tests independently.
for L in css go html json markdown python rust toml typescript; do
  cases=$(cargo test --offline -p "idiomatic-sh-ryo-$L" --lib -- --list) || exit 1
  grep -Eq '(^|::)walk_behavior: test$' <<< "$cases" || exit 1
  grep -Eq '(^|::)project_behavior: test$' <<< "$cases" || exit 1
  cargo test --offline -p "idiomatic-sh-ryo-$L" --no-fail-fast || exit 1
done
# Expect nine registered walk tests and nine registered project tests. Each package exits successfully.
# B3: list each built crate's public items and compare them with api.txt.
for L in css go html json markdown python rust toml typescript; do
  cargo public-api -p idiomatic-sh-ryo-$L -sss > /tmp/ryo_$L.api && \
    python3 "$C/checks/listing-diff.py" "ryo_$L" "/tmp/ryo_$L.api" || exit 1
done
# B4: nothing of the SDK, the second contract, the old tree writer, the old words or a per-row dyn remains.
git -C "$TREE" grep -n -E 'ryo::languages|ryo::(fills|reads|link)!|ParseContract|NodeTableBuilder|FileWords|dyn (languages::)?Rows' \
  -- crates/ryo/crates/languages ':!crates/ryo/crates/languages/*/tests/fixtures' ':!crates/ryo/crates/languages/*/benchmarks/linters/*/rules' && exit 1
test "$?" -eq 1 || exit 1
# Scan attribute token trees including nested cfg_attr, across source, tests and benchmark targets.
{
  git -C "$TREE" ls-files -z -- 'crates/ryo/crates/languages/**/*.rs' ':!**/tests/fixtures/**' ':!**/benchmarks/linters/*/rules/**'
  git -C "$TREE" ls-files -z -- 'crates/ryo/crates/languages/*/tests/fixtures/**/expected.rs'
} | (cd "$TREE" && python3 "$C/languages/check-attributes.py")
# B5: no lib.rs offers walk() or walk_with_settings(), generic or not.
git -C "$TREE" grep -n -E 'pub fn walk(_with_settings)?(<|\()' -- 'crates/ryo/crates/languages/*/src/lib.rs' && exit 1
test "$?" -eq 1 || exit 1
# B7: each language runs ryo_language_test::connection_cases! once in its walk use_case_test.rs and passes all 13 checks.
for L in css go html json markdown python rust toml typescript; do
  git -C "$TREE" grep -q 'ryo_language_test::connection_cases!' -- "crates/ryo/crates/languages/idiomatic-sh-ryo-$L/src/inbound/use_cases/walk/use_case_test.rs" || exit 1
  test "$(cargo test --offline -p "idiomatic-sh-ryo-$L" --lib -- --list | grep -c -E '^(.*::)?(every_span_lies_inside_the_file|every_kind_is_within_the_kind_count|a_recognised_sample_walks_and_is_lent_once|the_same_bytes_give_the_same_facts_twice|a_fill_answers_only_what_was_asked|a_fill_is_whole_whatever_the_demand|a_relation_never_answered_is_refused_with_its_cause|coverage_does_not_change_with_a_file|a_path_the_language_does_not_read_is_unsupported|an_empty_file_walks_without_error|notes_are_written_only_when_wanted|named_answers_once_per_schema_in_order|an_empty_project_resolves_with_no_rows): test$')" -eq 13 || exit 1
  cargo test --offline -p "idiomatic-sh-ryo-$L" --lib || exit 1
done
```

For I11 register the same fill and project fixtures, with identical file counts and bytes, on all nine reference
providers. Use the corresponding build 139 readers. Compare each size and measure with its locked operation. Use Go’s
2a207464c provider/bench.rs. For HTML, CSS, Markdown, JSON and TOML register each language’s
f4ae3bd802 benchmarks/provider/bench.rs on that implementation, adapting its read entry to Go’s pinned numbered
visit with all relations. Preserve each generated input, SIZE, worker count, timed operation and fastest-of-five
repetitions on both arms. Name the separate workloads generated_every_relation, fill and project. Each bench prints a
tab-separated P36 record with workload, tN/N, t4N/(4N) and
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
| I6 | findings identical to build 139 and the parity scores hold | `bash $P/landing/landing-gate.sh HEAD $TREE $IMAGES` | prints "step 1 exit 0" .. "step 5 exit 0" and exits 0 (step 1: Ruff 12,770/13,167 overall; dagster 412/413 and 411/413, Oxlint 2,644/2,687, Clippy 1,015/1,015, Tastemaker 294/294) |
| I7 | the Tastemaker entries of section 3 item 8 hold | `(cd crates/ryo && ../../target/release/tm check)` | exits 0 with no finding under crates/languages/ |
| I8 | instructions per language crate within +0.2% of build 139 (G1) | see I8 below | prints no BREACH line; every CRATE ryo_<language> line of at least 1% within +0.2% |
| I9 | allocator calls within +0.5% (G3) | see I9 below | one MALLOC line per project, delta at most +0.5%, no BREACH line |
| I10 | no test-only or profiling symbol in a default binary (G4, G5) | see I10 below | all five nonempty symbol tables clean, all three metered controls pass and G6 passes |
| I11 | the provider benches grow linearly from N to 4N | see I11 below | all matched per-size timings pass and each workload passes its growth check |
| I12 | each crate is profiled through its bench | see I12 below | exits 0 and writes /tmp/ryo_<L>-profile/by-crate.json for each of the nine |
| I13 | every per-crate measure names each crate | see I13 below | zero missing measures, positive exercising samples |
| I14 | actual point tools exercise each provider | see I14 below | exits zero for all nine verified capture bundles |
| I15 | walk and fill answers match each provider’s expected rows and refusals | see I15 below | exits zero for all nine with positive test counts and exact expected outcomes |

```bash
# I1: every test of the nine, with fixtures.
for L in css go html json markdown python rust toml typescript; do
  cargo test -p idiomatic-sh-ryo-$L || exit 1
done
# I2: the allocation test alone.
for L in css go html json markdown python rust toml typescript; do
  cargo test -p idiomatic-sh-ryo-$L --test allocation || exit 1
done
# I3: the provider benches compile.
for L in css go html json markdown python rust toml typescript; do
  cargo bench -p idiomatic-sh-ryo-$L --bench provider --no-run || exit 1
done
# I4: each crate's direct Ryo dependencies.
for L in css go html json markdown python rust toml typescript; do
  cargo tree -p idiomatic-sh-ryo-$L --edges normal --depth 1 --prefix none | grep '^idiomatic-sh-ryo' | sort -u
done
# I5: the engine names neither relation.
git -C "$TREE" grep -n -E 'IndentRegion|\bMention\b' -- crates/ryo/crates/domain crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src && exit 1
test "$?" -eq 1 || exit 1
# I8: after builds/26-integrate.txt produces paired traces, price five workloads. Accumulate all failures.
for p in fastapi dagster hono ripgrep root; do
  log="$artifacts/$p-ir.price"
  PRICE_BY_CRATE=1 MECH_PROJECT="$p" python3 "$S/price-root-split.py" "$TAG" > "$log" || failed_ir=1
  grep -Eq '^TOTAL b139=[1-9][0-9]* new=[1-9][0-9]*' "$log" || failed_ir=1
  grep -q '^CRATES PASS:' "$log" || failed_ir=1
  if grep -Eq 'BREACH| OVER( |$)' "$log"; then failed_ir=1; fi
done
test "${failed_ir:-0}" = 0 || exit 1
# Expect five positive measured totals, total and eligible crates within +0.2%, zero breaches.
# I9: price allocator calls from the same paired traces.
for p in fastapi dagster hono ripgrep root; do
  log="$artifacts/$p-malloc.price"
  python3 "$S/price-malloc-calls.py" "$TAG" "$p" > "$log" || failed_malloc=1
  grep -Eq "^MALLOC $p b139=[1-9][0-9]* new=[1-9][0-9]*" "$log" || failed_malloc=1
  if grep -Eq 'BREACH| OVER( |$)' "$log"; then failed_malloc=1; fi
done
test "${failed_malloc:-0}" = 0 || exit 1
# Expect one measured MALLOC comparison per workload, all within +0.5%, zero breaches.
# I10: after building all images, run benchmarks/brief.md I15, including its three exercised metered twins.
python3 "$C/benchmarks/verify.py" symbols "$IMAGES" "$TREE/crates/ryo/target/release/ryo" || exit 1
# Expect zero, nonempty tables, complete G4/G5 exclusions; run gate-nocopy.md G6 default install/dependency commands.
# I11: paired absolute cost and growth. Fail on missing, duplicate or slower measures.
for L in css go html json markdown python rust toml typescript; do
  set -o pipefail
  for arm in REFERENCE CANDIDATE; do
    key=${arm}_MANIFEST
    cargo bench --manifest-path "${!key}" -p idiomatic-sh-ryo-$L --bench provider -- --sample-count 3 |
      awk -F '\t' '$1=="P36" {print}' > "/tmp/$L.$arm" || exit 1
  done
  awk -F '\t' 'function num(x){return x ~ /^-?[0-9]+([.][0-9]+)?([eE][+-]?[0-9]+)?$/}
    NF!=5 || !num($3) || !num($4) || !num($5) || $3+0<=0 || $4+0<=0 {bad=1}
    FILENAME==ARGV[1] {if (seen[$2]++) bad=1; n[$2]=$3; four[$2]=$4; growth[$2]=$5; next}
    (!($2 in n)) || matched[$2]++ || $3+0>n[$2]+0 || $4+0>four[$2]+0 || $5+0>growth[$2]+0 {bad=1}
END {for (w in n) if (!(w in matched)) bad=1; exit (bad || !("fill" in n) || !("project" in n) || !("generated_every_relation" in n))}' "/tmp/$L.REFERENCE" "/tmp/$L.CANDIDATE" ||
    exit 1
done
# I12: profile each language crate through its bench.
for L in css go html json markdown python rust toml typescript; do
  benchmark-collector profile "crate:ryo_$L" --by-crate --observers all --out "/tmp/ryo_$L-profile" || exit 1
  test -s "/tmp/ryo_$L-profile/by-crate.json" || exit 1
done
# I13: collect benchmarks I18 build evidence before joining the independent run captures.
benchmark-collector build-profile --out /tmp/build-profile || exit 1
set -eu
# Exit zero with build-only P39/P40 in by-crate.json, raw linked image sizes and compile-unit timings.
for L in css go html json markdown python rust toml typescript; do
  bench="/tmp/ryo_${L}-profile"
  case "$L" in
    python) image=vec; workloads="fastapi dagster" ;;
    rust) image=vec_rust; workloads=ripgrep ;;
    typescript) image=vec_ts; workloads=hono ;;
    *) jq -e --arg lib "ryo_$L" '.kinds["P6-samples"][$lib] | .unit == "samples" and (.value | numbers > 0)' \
         "$bench/by-crate.json" >/dev/null || { echo "missing positive samples: crate:ryo_$L"; exit 1; }
       python3 "$C/benchmarks/verify.py" matrix-set /tmp/build-profile "$bench" "$bench" "$bench" "ryo_$L"; continue ;;
  esac
  zero="/tmp/ryo_${L}-zero"
  benchmark-collector profile "image:$image" zero-file --by-crate --observers all --out "$zero"
  for workload in $workloads; do
    work="/tmp/ryo_${L}-$workload"
    benchmark-collector profile "image:$image" "$workload" --by-crate --observers all --out "$work"
    jq -e --arg lib "ryo_$L" '.kinds["P6-samples"][$lib] | .unit == "samples" and (.value | numbers > 0)' \
      "$work/by-crate.json" >/dev/null || { echo "missing positive samples: $workload ryo_$L"; exit 1; }
    python3 "$C/benchmarks/verify.py" matrix-set /tmp/build-profile "$bench" "$work" "$zero" "ryo_$L"
    meter="/tmp/ryo_${L}-$workload-metered"
    benchmark-collector profile "image:${image}_metered" "$workload" --by-crate --observers native --out "$meter"
    python3 "$C/benchmarks/verify.py" meter "$meter"
    # Expect zero with actual <provider>.walk.finished and the emitting provider's combined tool set and closed trace.
  done
done
# Expect zero and no diagnostics. Require finite positive P6 for each exercising workload/library, bench P6 for
# bench-only providers, P12 from applicable zero-file captures, P39 for each linked image and P40 per Cargo unit.
```

At the external profiler join, stage the six fixture compositions per provider. Each uses its own real link,
file and manifest fixture and prints the same conformance receipt. The fixture owns its expected counts in
the file `tests/fixtures/profile/counts.json`. Run I14 from the built workspace.

```bash
# I14: capture the six real fixture compositions for each emitting library.
for L in css go html json markdown python rust toml typescript; do
  export C CAP=$(mktemp -d)
  export L LANGUAGE_POINT_BINS="$artifacts/provider-point-fixtures/$L"
  export LANGUAGE_POINT_ORACLE="$PWD/crates/languages/idiomatic-sh-ryo-$L/tests/fixtures/profile/counts.json"
  bash "$C/languages/point-captures.sh" || exit 1
done
# Exit zero for all nine. Reject missing tool/point/library rows, zero calls, absent samples or unequal answers.
```

Run the local direct walk and project cases for the provider outcomes.

```bash
# I15: verify the actual outcomes reported by each provider against its own expected rows and refusals.
for L in css go html json markdown python rust toml typescript; do
  output=$(cargo test --offline -p "idiomatic-sh-ryo-$L" --lib walk_behavior) || exit 1
  grep -Eq 'test result: ok\. [1-9][0-9]* passed; 0 failed' <<< "$output" || exit 1
done
# Expect at least one passing walk behavior test per provider and zero failures.
```

For I13 run the separate real-tool captures of profiling.md §9.2 on each provider operation in I12 and the
exercising metered images. The fixture enters every variant listed in api.txt, including Python manifest/context
and Rust spread. Check exactly one aggregate per (emitting library, entered point, tool), its invocation count,
input/output rows and applicable outcome counts against the recording fixture. Require combined clock, counts,
trace, hardware and run_counters keys, matched Chrome spans and off-CPU/histogram values. Check allocations and
heap in separate allocator processes, instructions in the controlled Callgrind region, samples with the child's
perf FIFO and markers. Match positive samples and allocation-call totals to raw captures and the G3 price.
Preserve meter.txt and nonempty collection artifacts, reject absent point rows and unsupported PMU as measured
evidence. Repeat with Off on the same input: identical answer, zero tool rows and paired timing with Off.

The stub generator invokes `python_fixture_probes!()` for Python and `project_fixture_probe!` for Rust
and TypeScript so the all-target compile checks the provider’s production interface from its private test target.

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
