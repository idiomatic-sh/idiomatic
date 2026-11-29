DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 11 (then "more types should make you move faster"): the kit is fully named; every fixture call site is rewritten as sheet 5v "Kit call sites" lists (node(NodePlace(..)), name(ExpectedName(..)), span(ExpectedSpan {..}), FixtureShape/FixtureOracle for the two Options, ..).
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): python's fixtures take the per-file `Dictionary` (no `FixedIds`); the listing CALLS `Connection`; test groups `<x>_test/<group>/test.rs`.
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.161; review.md beside the sheet): every destination file is a concept directory plus a primitive file name (D2: R1 below; 27 module files that declared only husks are left behind); the six files over the 400-line rule are split (D4: R2 below); the use-case module files are given exactly (I4); the LEAK move of `indent-region` to python and `mention` to rust is made whole (`named_declarations`, `Fillers::named`, the fill, its test, the frozen keys; I4); `named` is written in all nine; the DONE WHEN lines run as written (I1, I4); counts redone.

```
BEAD: ryo-fmx3.1.13.23.5.20            WORKTREE: /workspaces/ryo-build/languages   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/languages/idiomatic-sh-ryo-{python, typescript, rust, go, html, css, markdown, json, toml}   (nine crates, one landing,
       the same landing as outbound/language)
SHEET: build/ports/stage2/contracts/languages/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 1,217 rows covering all 10,761 tip files under crates/ryo/languages: 623 path-only, 288 signature, 124 rewritten,
   19 restored-main, 15 restored-133, 148 left-behind; 9 rows for the Tastemaker definitions and the LEAK files that come from other
   crates' paths). Rows per language: python 405, rust 172, go 153, typescript 139, toml 74, markdown 73, json 67, css 63, html 62.
   [changed: REVIEW 29 Nov: D2, D4, I2, I4: was 1,085 rows (674/249/9/19/15/119)]
   R1 (D2, REVIEW 29 Nov): a file named by its concept, `P/N.rs`, moves to `P/N/service.rs` (a reader's to `walk/readers/N/composition.rs`,
     a syntax adapter's traversal to `adapters/<library>/writer/service.rs`, the language spec's adapter writer) and a new module file
     `P/N.rs` holds only `mod` lines (given on its row). The moved text is unchanged except: each `super::` gains one `super::` per added
     level; each `pub(super)` item becomes `pub(in crate::<P as a module path>)`; every caller's `P::N::Item` becomes `P::N::service::Item`
     (or `..::composition::Item`). A module file that held code (python `settings.rs`, `walk/named.rs`, typescript `fields/numbered.rs`)
     moves its code the same way; each row says where.
   R2 (D4, REVIEW 29 Nov): a file over the 400-line rule is split by the line ranges on its two rows; each part keeps the `use` lines
     its items name; an item one part names in the other becomes `pub(in crate::<the concept's module path>)` where it was private
     (struct fields included); every caller's path follows the item.
   2a207464c crates/ryo/languages/<lang>/**         -> crates/ryo/crates/languages/idiomatic-sh-ryo-<lang>/**   path-only, except:
     Cargo.toml                                       rewritten: ryo_language alone among Ryo crates (python also drops its unused ryo_relations)
     src/lib.rs                                       signature: linked() -> ryo_language::LanguageConnection; walk(), walk_with_settings() leave
     tastemaker.toml                                  signature: contracts = ["ryo_language::*"]
     src/inbound/contracts/** -> src/inbound/use_cases/** (contract.rs -> use_case.rs): walk/contract.rs, walk/fillers.rs, project/contract.rs signature
     src/inbound/contracts/parse/contract.rs (and parse.rs, python's parse/constants.rs)   left-behind: ParseContract only wraps the walk (22.1)
     python src/inbound/contracts/parse/readers/** -> src/inbound/use_cases/walk/readers/**   path-only (the fills under the wrong word)
     every file that writes `&mut dyn Rows`, names NodeTable/NodeTableBuilder/node_table::, FileWords/facts::text/facts::fixed, an
       Option answer of the author library, or ParseUseCase/parse_engine: signature, with the reason on its row (249 rows)
     src/fixtures/contracts.rs (go, rust, python): fixtures::walk() replaces fixtures::contracts::parse(); python walking.rs, configuration.rs
     96 comment-only files (python 61, typescript 17, rust 9, toml 7, go 1, json 1)   left-behind (22.4; the sheet counted 30 non-test
       husks at first; CONSIST 28 Nov: 96 by a scan of every .rs file with no line but comments, less rust's 4 parse fixtures, which
       are inputs: tests/fixtures/manifests/patched/{app,y}/src/lib.rs, tests/fixtures/suite/valid/{0000_empty,0024_const_item}.rs)
   f4ae3bd802 tests/allocation.rs (all nine), benchmarks/provider/bench.rs (eight; go's is re-pointed), typescript performance/{embedded,
     manifest_reading}   restored-main, restated on the walk (22.3); python's tip fillers and manifest_reading benches built again
   f0219b3b3 syntax adapter tests whose subject still exists: python 7, typescript 2, rust 2 (with its 18 inline scenarios), go 1, toml 3
     restored-133, restated on the walk's tree; 4 whose subject is gone are left behind
2. BUILD TO api.txt (53 public lines, all FACTORIES: python 19, rust 6, the other seven 4 each; 184 listed private with reasons) [changed: RECHECK 29 Nov: A1: was "164 listed private", before PROFILING's replaced-in-place lines; the listing's two PROFILING template lines (`ryo_<language>::fixtures::walk<I>`, python's `contracts::{..}<I>`) are not items: their change to the nine `fixtures::walk` and five python `contracts::*` lines waits on the probe (recheck/languages-languages.md, A7)].
   [changed: REVIEW 29 Nov: A5, A7, D2: was 48 and 165; `fixtures::contracts` (python, rust) were public and unlisted; python's
   settings are `settings::types::PythonTargetVersion` and `settings::parser_settings::value::PythonParserSettings`]
   The built crates' generated listings together must equal it. Product surface per crate: linked() (python also linked_with_settings
   and settings); behind `fixtures`: fixtures::walk(), fixtures::expected() (python also walk_with_settings, fixtures::contracts::*).
   Each language implements WalkUseCase and ProjectUseCase by their full paths, privately; no default bodies to inherit.
3. MAY IMPORT: ryo_language only (every word through its re-exports). Outside, as at the tip: python num-bigint, strum, serde, serde_json,  [changed: PROFILING 29 Nov: unchanged: the kit comes through `ryo_language`'s re-export `ryo_language::Instruments`; dev: idiomatic-sh-ryo-measure with features ["fixtures"] for the points and allocation tests]  [changed: RECHECK-SHARED 29 Nov: N57 (a language reaches measure through `ryo_language`'s re-export): no dev-dependency on measure: the points and allocation tests name `ryo_language::{Kit, CountingAllocator}` and, through `ryo_language`'s `fixtures` (already a dev-dependency feature), `ryo_language::{RecordingCounts, RecordingKit, reports_every_point}`, so a language depends on `ryo_language` alone under every binding (`language-depends-on-ryo-only` 0.3.0, the allowlist)]
   toml, pyproject-toml, pep508_rs, thiserror, postcard, ruff_python_parser, ruff_python_ast, ruff_text_size, unicode-properties;
   typescript serde, postcard, serde_json, globset, thiserror, jsonc-parser, yaml_serde, strum, oxc_{allocator, ast, ast_visit, syntax,
   parser, span, semantic, cfg, regular_expression}; rust thiserror, toml, serde, globset, rayon (JobSchedulingPort, on the caller's
   pool), strum, cargo-platform, postcard, ra_ap_syntax, ra_ap_parser, unicode-ident, rustc-literal-escaper; go postcard, serde, strum,
   thiserror, tree-sitter, tree-sitter-go; html strum, swc_html_parser, swc_html_ast, swc_common, serde_json, swc_atoms; css strum,
   cssparser; markdown strum, pulldown-cmark; json strum, jsonc-parser, serde_json; toml strum, toml_parser, toml. No SDK.
4. TESTS (tests.tsv, 385 rows: 269 carried, 65 restated, 51 new) [changed: RECHECK 29 Nov: I3, N42: nine `<language>_enters_every_point` rows added; was 376 rows, 42 new]. Per language carried/restated/new: python 74/25/5, typescript 38/4/5,
   rust 80/5/5, go 29/3/5, html 10/6/4, css 11/5/4, markdown 10/6/4, json 9/6/4, toml 8/5/4; 2 Tastemaker rows. [changed: REVIEW 29 Nov:
   I3: was 339 (247/52/40), counted before the FACT and LEAK rows] Every real #[test] at the tip (the
   sheet's 500 includes 208 #[test] lines in rust's source fixtures, text the rust language reads, not tests); conformance, routes, numbered in all
   nine; the restored allocation test and B133 adapter tests; new per language: the walk contract cases (and the project contract for
   the four with manifests), the growth harness for the eight that lack it, the steady-state fill and the per-column crossing rows.
5. PERF TO HOLD: perf rows 3 (python fills read Demand; the I001 cost, open ryo-fmx3.1.16.13), 4 (python's walk answers uses_project
   true), 5 (one numbered visit through NumberedWalk), 12, 24 (one file view per file, FileTree Sync), 31 and 44 (python's binding and
   name fills, helpers generic), 33 (python's one-pass walker through FileTreeWriter's inherent calls), 39 (one Dictionary; Django
   instructions at build 139's or better), 45. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: Ruff (dagster, Django, pandas, fastapi), Oxlint (hono, vite) and Clippy (ripgrep, clap) CPU, peak and ten-worker
   wall at build 139 or better beyond noise, parity unchanged (Ruff 412/413 and 411/413 on dagster, Oxlint 2,644/2,687, Clippy
   1,015/1,015, Tastemaker 294/294); G1 instructions per language crate no more than +0.2% (fastapi, dagster, hono, ripgrep,
   root); G3 allocator calls no more than +0.5%; G4/G5 no fixture, `RecordingInstruments` or `profile_tools` symbol in `tm`, `vec`, `vec_ts`, `vec_rust` or the release `ryo` [changed: RECHECK 29 Nov: N54]. [changed: SIMPLER 29 Nov: owner "simplify it"]
   The named path of `indent-region` (python; read by Ruff's noqa fragment on every file) and `mention` (rust; two Tastemaker rules) is
   held by the same cells, parity and G1 rows (leaks.md item 1); no cell of its own.  [changed: REVIEW 29 Nov: F4, H2: the LEAK move's cost named]
   EXPECTED IMPROVEMENTS: none of their own (gate-outcome.md). Row 3's +12% fastapi and +16 to +27% dagster stay open
   (ryo-fmx3.1.16.13, not a work-order item), so the Python CPU cells cannot reach the c63 figures (R60 0.86 / 4.63 / 6.14 / 9.65).
6. TASTEMAKER: the language spec idiomatic.ryo/language@0.5.0 per crate; internal-package-allowlist with allowed-packages =
   ["idiomatic-sh-ryo-language"] (V89); provider-imports allowing ryo_language::* (V90); collection-members with ryo_language::FillItem
   (relations, links) and ManifestItem (manifests) (V91); item-contract; item-fixtures; absence-cites-the-standard; each crate's own
   tastemaker.toml with no-library-types-at-boundary contracts = ["ryo_language::*"] (tm-entries.md, languages).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; E, TREE, IMAGES, TAG below the block):
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      for L in css go html json markdown python rust toml typescript; do RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-$L --all-targets --all-features --offline || echo "FAIL $L"; done   prints no FAIL line and no warning
      for L in css go html json markdown python rust toml typescript; do cargo test -p idiomatic-sh-ryo-$L --features fixtures --no-fail-fast; done   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      for L in css go html json markdown python rust toml typescript; do cargo public-api -p idiomatic-sh-ryo-$L --features fixtures -sss > /tmp/ryo_$L.api && python3 $C/checks/listing-diff.py ryo_$L /tmp/ryo_$L.api; done   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff)
      git grep -n -E 'ryo::languages|ryo::(fills|reads|link)!|ParseContract|NodeTableBuilder|FileWords|dyn (languages::)?Rows' -- crates/ryo/crates/languages    prints nothing
      git grep -n -E 'pub fn walk(_with_settings)?\(' -- 'crates/ryo/crates/languages/*/src/lib.rs'    prints nothing
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      for L in css go html json markdown python rust toml typescript; do cargo test -p idiomatic-sh-ryo-$L --features fixtures || echo "FAIL $L"; done   prints no FAIL line: that language's rows of tests.tsv pass, none ignored
      for L in css go html json markdown python rust toml typescript; do cargo test -p idiomatic-sh-ryo-$L --test allocation || echo "FAIL $L"; done   prints no FAIL line (the test runs alone in its process)
      for L in css go html json markdown python rust toml typescript; do cargo bench -p idiomatic-sh-ryo-$L --bench provider --no-run || echo "FAIL $L"; done   prints no FAIL line (python and typescript build their performance workloads in the same target)
      for L in css go html json markdown python rust toml typescript; do cargo tree -p idiomatic-sh-ryo-$L --edges normal --depth 1 --prefix none | grep '^idiomatic-sh-ryo' | sort -u; done   prints, for each L, `idiomatic-sh-ryo-$L` and `idiomatic-sh-ryo-language` only
      git grep -n -E 'IndentRegion|\bMention\b' -- crates/ryo/crates/domain crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src    prints nothing (the two relations are python's and rust's own; LEAK 29 Nov)
      bash $E/build/ports/landing/landing-gate.sh HEAD $TREE $IMAGES   prints "step 1 exit 0" .. "step 5 exit 0" and exits 0 (step 1: findings identical to build 139, Ruff 412/413 and 411/413 on dagster, Oxlint 2,644/2,687, Clippy 1,015/1,015, Tastemaker 294/294)
      (cd crates/ryo && ../../target/release/tm check)   exits 0 with no finding under crates/languages/ (the entries of line 6)
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $E/build/one-engine/scripts/price-root-split.py $TAG || echo "BREACH $p"; done   prints no BREACH line and every CRATE ryo_<language> line of at least 1% within +0.2% of build 139 (gate-nocopy.md G1)
      for p in fastapi dagster hono ripgrep root; do python3 $E/build/one-engine/scripts/price-malloc-calls.py $TAG $p || echo "BREACH $p"; done   prints one MALLOC line per project with delta at most +0.5% and no BREACH line (gate-nocopy.md G3)
      for i in tm vec vec_ts vec_rust ryo; do nm --defined-only "$IMAGES/$i" | grep -cE 'profile_tools|RecordingInstruments|Crossings|CountingStore|CountingAllocator'; done   prints 0 five times (gate-nocopy.md G4, G5) [changed: RECHECK 29 Nov: N54: G5's names and the release `ryo`]  [changed: REVIEW 29 Nov: I1, I4: the `for L:` lines were not shell (now `for L in ..; do ..; done`), the parity and gate lines were prose (now landing-gate.sh step 1 and gate-nocopy.md's G1, G3, G4 commands), `tm check crates/ryo` named no binary; the LEAK grep is new] [changed: SIMPLER 29 Nov: owner "simplify it"]
8. DO NOT: keep ParseContract or a second walk; name the SDK or any Ryo crate but ryo_language; leave a `&mut dyn Rows` in a fill
   path; keep walk() on the product surface; carry a comment-only file or a module file of husks; leave a file named by its concept or over 400 lines (R1, R2); change what any language fills (columns and rows stay as at
   the tip, the frozen routes prove it); restore an old-reader item test whose code is gone.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/17-languages.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `ryo_css::linked`, `ryo_go::linked`, `ryo_html::linked`, `ryo_json::linked`, `ryo_markdown::linked`, `ryo_python::linked`, `ryo_rust::linked`, `ryo_toml::linked`, `ryo_typescript::linked`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_measure::InstrumentsOff` in the product and gate images)  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: none of its own type (no `<Crate>Point`): each language enters `ryo_language::LanguagePoint` variants inside its own walk and project reader (profiling-beads/17-languages.md:103-109): python `language.walk.syntax`, `language.walk.model` (per file), `language.project.manifest`, `language.project.context` (per run); typescript `language.walk.recognize`, `language.walk.syntax` (per file); rust `language.walk.syntax`, `language.walk.tree` (per file), `language.project.spread` (per run); go `language.walk.syntax`, `language.walk.tree` (per file); html, css, markdown, json, toml `language.walk.syntax` (per file); every other point is placed by ryo_language  [changed: RECHECK 29 Nov: N34, N50, N56: was "none (no point of its own; see TAKES INSTRUMENTS)", while LANDING GATE gates the points a language places]
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      all nine: each tree element written inside the syntax adapter: none: per-element
      all nine: one `Fillers::<relation>` row written: none: per-row
      all nine: recognising a path (`recognizes`): none: per-element
      python: one file's note decoded: none: per-element
      rust: one project job: none: per-element
   SWAPPABLE PARTS: all nine: the parser library (syntax port) -> already: the language's own `SyntaxPort`, built in its `linked` (the crate's factory) and held in `WalkPorts` (one `dyn` call per file, decision 5); python: module context, manifest readers, notes codec -> already: `ProjectContract::new(adapters, notes, module_context)` inside `linked`; rust: the job scheduler -> already: `ProjectContract::new(.., scheduler: Arc<dyn JobSchedulingPort>)` inside `linked` (scheduler decision 5: stays the language's)  [changed: RECHECK 29 Nov: N52, N56: the line was cut off twice ("per fi;", "(scheduler decision"); restored from profiling-beads/17-languages.md:26, :35, :43]
   OWNS: P34, P36
   BENCH: benchmarks/provider/bench.rs (`[[bench]] name = "provider"`, divan, harness = false; moves.tsv:389 and its eight siblings) [changed: RECHECK 29 Nov: N36: was "benches/performance.rs", which no row moves and DONE WHEN does not run] through the crate's public `linked` and `fixtures` with `InstrumentsOff::new()`: `provider` (all nine): walk, fill per relation, project, at N and 4N; python `fillers` registered (G11), each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE:
      python `language.walk.syntax`, `language.walk.model` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      typescript `language.walk.recognize`, `language.walk.syntax` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff (no typescript there: also on hono, `vec_ts`). [changed: SIMPLER 29 Nov: owner "simplify it"]
      rust `language.walk.syntax`, `language.walk.tree` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff (no rust there: also on ripgrep, `vec_rust`). [changed: SIMPLER 29 Nov: owner "simplify it"]
      go, html, css, markdown, json, toml `language.walk.syntax`, go `language.walk.tree` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff (their own files run only in their provider benches: the bench at N and 4N no worse than build 139's). [changed: SIMPLER 29 Nov: owner "simplify it"]
   MAY IMPORT gains: nothing (the kit is `ryo_language::Instruments`; `RecordingInstruments`, `CountingAllocator` are `ryo_language`'s re-exports too) [changed: RECHECK-SHARED 29 Nov: N57 (a language reaches measure through `ryo_language`'s re-export): was "dev: idiomatic-sh-ryo-measure with features [\"fixtures\"]"] [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   for L in css go html json markdown python rust toml typescript; do cargo bench -p idiomatic-sh-ryo-$L --bench provider -- --sample-count 3 || echo "FAIL $L"; done   prints the three growth measures for each bench and no FAIL line
   for L in css go html json markdown python rust toml typescript; do benchmark-collector profile crate:ryo_$L --by-crate --observers all --out /tmp/ryo_$L-profile || echo "FAIL $L"; done   writes /tmp/ryo_<L>-profile/by-crate.json for each of the nine and prints no FAIL line
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static languages && for L in css go html json markdown python rust toml typescript; do python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_$L-profile --crate ryo_$L; done   prints nothing  [changed: RECHECK 29 Nov: N6, N59: the three lines ran python alone; every language crate is its own lib in every per-crate measure]

DECIDED: DECISIONS.md 22.1, accepted 29 Nov (owner: accept all picks for now): all nine on the one contract, ParseContract dropped, same landing as outbound/language
DECIDED: DECISIONS.md 22.2, accepted 29 Nov (owner: accept all picks for now): walk() off the product surface; fixtures::walk() in every language
DECIDED: DECISIONS.md 22.3, accepted 29 Nov (owner: accept all picks for now): restore the allocation test and the provider bench in all nine, plus python's and typescript's workloads
DECIDED: DECISIONS.md 22.5, accepted 29 Nov (owner: accept all picks for now): delete the 96 comment-only files
$E = /workspaces/ryo-poc-evidence/next; $TREE = a checkout of HEAD; $IMAGES = the images build/ports/images.sh builds from HEAD; $TAG = the integrator's price-line-run.py tag (gate-nocopy.md G1 step 1).  [changed: REVIEW 29 Nov: I4]
```
