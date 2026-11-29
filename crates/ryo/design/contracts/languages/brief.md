DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/languages/idiomatic-sh-ryo-{python, typescript, rust, go, html, css, markdown, json, toml}   (nine crates, one landing,
       the same landing as outbound/language)
SHEET: build/ports/stage2/contracts/languages/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 1,085 rows covering all 10,761 tip files under crates/ryo/languages: 674 path-only, 249 signature, 9 rewritten,
   19 restored-main, 15 restored-133, 119 left-behind). Rows per language: python 333, rust 151, go 129, typescript 126, toml 73,
   markdown 71, json 65, css 62, html 60.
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
2. BUILD TO api.txt (48 public lines, all FACTORIES: python 15, rust 5, the other seven 4 each; 165 listed private with reasons).
   The built crates' generated listings together must equal it. Product surface per crate: linked() (python also linked_with_settings
   and settings); behind `fixtures`: fixtures::walk(), fixtures::expected() (python also walk_with_settings, fixtures::contracts::*).
   Each language implements WalkUseCase and ProjectUseCase by their full paths, privately; no default bodies to inherit.
3. MAY IMPORT: ryo_language only (every word through its re-exports). Outside, as at the tip: python num-bigint, strum, serde, serde_json,
   toml, pyproject-toml, pep508_rs, thiserror, postcard, ruff_python_parser, ruff_python_ast, ruff_text_size, unicode-properties;
   typescript serde, postcard, serde_json, globset, thiserror, jsonc-parser, yaml_serde, strum, oxc_{allocator, ast, ast_visit, syntax,
   parser, span, semantic, cfg, regular_expression}; rust thiserror, toml, serde, globset, rayon (JobSchedulingPort, on the caller's
   pool), strum, cargo-platform, postcard, ra_ap_syntax, ra_ap_parser, unicode-ident, rustc-literal-escaper; go postcard, serde, strum,
   thiserror, tree-sitter, tree-sitter-go; html strum, swc_html_parser, swc_html_ast, swc_common, serde_json, swc_atoms; css strum,
   cssparser; markdown strum, pulldown-cmark; json strum, jsonc-parser, serde_json; toml strum, toml_parser, toml. No SDK.
4. TESTS (tests.tsv, 339 rows: 247 carried, 52 restated, 40 new). Per language carried/restated/new: python 70/20/5, typescript 35/3/5,
   rust 77/3/5, go 27/2/5, html 8/5/4, css 9/4/4, markdown 8/5/4, json 7/5/4, toml 6/5/4. Every real #[test] at the tip (the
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
   root); G3 allocator calls no more than +0.5%; G4 no fixture symbol in a release image.
   EXPECTED IMPROVEMENTS: none of their own (gate-outcome.md). Row 3's +12% fastapi and +16 to +27% dagster stay open
   (ryo-fmx3.1.16.13, not a work-order item), so the Python CPU cells cannot reach the c63 figures (R60 0.86 / 4.63 / 6.14 / 9.65).
6. TASTEMAKER: the language spec idiomatic.ryo/language@0.5.0 per crate; internal-package-allowlist with allowed-packages =
   ["idiomatic-sh-ryo-language"] (V89); provider-imports allowing ryo_language::* (V90); collection-members with ryo_language::FillItem
   (relations, links) and ManifestItem (manifests) (V91); item-contract; item-fixtures; absence-cites-the-standard; each crate's own
   tastemaker.toml with no-library-types-at-boundary contracts = ["ryo_language::*"] (tm-entries.md, languages).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; L in the nine):
   for L in css go html json markdown python rust toml typescript: cargo public-api -p idiomatic-sh-ryo-$L --features fixtures -sss > /tmp/ryo_$L.api; python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_$L /tmp/ryo_$L.api   prints nothing for each (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff)
   for L: cargo test -p idiomatic-sh-ryo-$L --features fixtures             (that language's rows of tests.tsv pass; none ignored)
   for L: cargo test -p idiomatic-sh-ryo-$L --test allocation               (alone in its process)
   for L: cargo bench -p idiomatic-sh-ryo-$L --bench provider --no-run      (python and typescript: their performance workloads too)
   for L: cargo tree -p idiomatic-sh-ryo-$L --edges normal --depth 1 | grep 'idiomatic-sh-ryo'    prints itself and idiomatic-sh-ryo-language only
   git grep -n -E 'ryo::languages|ryo::(fills|reads|link)!|ParseContract|NodeTableBuilder|FileWords|dyn (languages::)?Rows' -- crates/ryo/crates/languages    prints nothing
   git grep -n -E 'pub fn walk(_with_settings)?\(' -- 'crates/ryo/crates/languages/*/src/lib.rs'    prints nothing
   the Ruff, Oxlint and Clippy parity suites and the Tastemaker check give the parity of line 5
   tm check crates/ryo    passes the entries of line 6 with no new violation
   gate-nocopy.md G1, G3, G4 lines for the nine crates print PASS
8. DO NOT: keep ParseContract or a second walk; name the SDK or any Ryo crate but ryo_language; leave a `&mut dyn Rows` in a fill
   path; keep walk() on the product surface; carry a comment-only file; change what any language fills (columns and rows stay as at
   the tip, the frozen routes prove it); restore an old-reader item test whose code is gone.

DECIDED: DECISIONS.md 22.1, accepted 29 Nov (owner: accept all picks for now): all nine on the one contract, ParseContract dropped, same landing as outbound/language
DECIDED: DECISIONS.md 22.2, accepted 29 Nov (owner: accept all picks for now): walk() off the product surface; fixtures::walk() in every language
DECIDED: DECISIONS.md 22.3, accepted 29 Nov (owner: accept all picks for now): restore the allocation test and the provider bench in all nine, plus python's and typescript's workloads
DECIDED: DECISIONS.md 22.5, accepted 29 Nov (owner: accept all picks for now): delete the 96 comment-only files
```
