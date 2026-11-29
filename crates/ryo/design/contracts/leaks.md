# Leaks: language and benchmark concepts in the Ryo crates (checklist L, bead ryo-fmx3.1.13.23.4.134)

Owner, 29 Nov: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo
crates". Script: [`checks/leaks.py`](checks/leaks.py). Run: `python3 checks/leaks.py` (prints one line per leak, exit 1
on any), `--plant` (the planted-leak proof), `--vocab` (vocabulary sizes).

STATUS (29 Nov, applied; bead ryo-fmx3.1.13.23.4.134): **`python3 checks/leaks.py` prints nothing** (2,253 files, 185,233
lines; 0 leaks; 12 allowlist rows) and `--plant` catches all three plants. Every fix below is applied in the sheets, listings,
work orders (moves.tsv) and tests.tsv, tagged `[changed: LEAK 29 Nov (leaks.md item N): ..]`. Before the fixes the script found
295 leak lines in 53 moved files, none in a listing, sheet or summary code block, or brief.

How a moved line is fixed without touching the code it comes from: the row's note says how the builder writes the line,
`L<n> «old» -> «new»` (`L<a>-<b>` for every line of a range holding `old`), or that the line is not carried, `L<n> drop`.
`leaks.py` reads each such line as the builder writes it, so the replacement is itself scanned, and reports a rewrite whose
`old` is on none of its lines (STALE), so a note cannot drift from the code. Where a whole file is the leak, the file leaves
the Ryo crate: its row becomes `left-behind: to <crate>` and the receiving crate's moves.tsv carries it (indent-region and
mention to languages/python and languages/rust; the SDK's validate oracle and the command line's four Tastemaker-rule replay
files to the benchmark tool).

Applied, by section below: A (rows 245-247, 281-283 left behind to their languages, languages/moves.tsv carries them through
`WalkUseCase::named_declarations()` and `Fillers::named`; rows 43, 55, 56, 82, outbound/language 93, edges/sdk 6 drop the
arms; the catalog lists 78 relations); B, C (rewrites on each row named); D (items 24 and 25: the files move to
tools/benchmark, the SDK gains its own neutral refusal cases; items 26-30 rewrites); E (domain/relations gains
`Catalog::tree_reading -> TreeReading { Nodes, Edges, Places, TokenLinks, Filled }`, and screen rows 37, 46, 78, operators row
594 and plan row 61 decide through it and `Catalog::kind_column`, never by a relation's name).

## What was scanned

- Crates: the 20 sheets that are not `languages/`, `benchmarks/` or DROPPED (`inbound/describe`).
- (a) Listings and pages: every item line of each `api.txt` up to `# NO LONGER PUBLIC` (the two-space tag is the record,
  not the item); every fenced code block of each `sheet.md` and `summary.md` (prose, tables and `//` comments explain; a
  line quoting a language's or a benchmark's code, `@rev:crates/ryo/languages/..`, shows another crate's code); every
  line of each `brief.md`, read only for the one-language relations and kinds (a brief names the corpora it measures,
  "Python start-up", the rules whose cost a gate holds, `RUF100`, the `python3` its checks run with, the lint gate).
- (b) Moved code: every row of each of those crates' `moves.tsv` whose change is not `left-behind` or `dropped` and whose
  destination is outside `languages/`, `tools/` and `benchmarks/`: the source file or its line range, read with
  `git cat-file` at the row's own revision (2a207464c, f4ae3bd802 and the branch revisions) from
  `/workspaces/idiomatic-public-benchmark`, `{a,b}` and `**` expanded. 2,251 files, 185,417 lines.
- Vocabularies, read at the tip 2a207464c:
  - L1: the language names (and `cpython`, `ecmascript`, `pyproject`), `Go` as written, the short forms `py ts tsx js jsx
    mjs cjs pyi rs` as word parts of an identifier; one language's ecosystem words and manifests (`npm pnpm yarn pypi pep
    pip poetry uv tsconfig fstring`, `package.json`, `go.mod`, `pyproject.toml`, `uv.lock`, `bun.lock`, `f-string`);
    1,047 kinds and fields of the nine languages (the `Node`, `Token`, `Extra`, `Field` enums and Go's `Role`), of which
    635 belong to one language and have two words or more, matched in string literals as kebab case (as an identifier
    the same spelling is Ryo's own type: `NameRef`, `TypeName`, `ParameterName`, `ImportDeclaration`); the relations only
    one language can fill, from each language's `walk/fillers.rs`: a relation is one language's when every other
    language answers `NoSuchConstruct` or another `Not*` cause, never `NotYetRead` (a concept another language could
    fill is shared even when only one fills it today). Result: `indent_region` (python) and `mention` (rust); every other
    single-filler relation (`identifier`, `flow_*`, `binding_*`, `pattern_*`, ...) has `NotYetRead` answers and is shared.
    In non-test moved code, an extension, glob or file name of one language's sources.
  - L2: the 418 Ruff codes, 70 Clippy ids and 96 Oxlint `plugin.rule` ids (with their rule part) that are rule
    directories of the three packs; the linter and plugin names (`ruff oxlint clippy eslint pylint flake8 pyflakes
    pycodestyle biome oxc unicorn`). Exactly the pack's codes: `E0603` is rustc's, `B133` is build 133.
  - L3: a whole string literal in non-test, non-comment code outside the catalog crate (domain/relations declares the
    catalog) that is a relation name or a kind any language declares.
  - L4: a path or name of a benchmark pack, case or reference (`benchmarks/`, `linters/`, `cases.toml`,
    `benchmark.toml`, `reference_cases`, the benchmark crates).

## Planted leaks: each is caught

`python3 checks/leaks.py --plant` changes the real inputs in memory only and requires each plant in the output:

| Plant | Where | Caught as |
|---|---|---|
| a rule code in a listing | domain/operators `api.txt:1`: `pub fn ryo_operators::kernels::service::f401_unused_import(..)` | `L2 F401` |
| a language name in a moved file | application/execute, `@2a207464c:crates/ryo/crates/executor/src/lib.rs:1`: `// a Python file's trailing comments are read here` | `L1 python` |
| a language-only relation literal in a domain service | domain/plan, `@2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/axes/service.rs:1`: `if relation == "indent-region" { return; }` | `L1 indent_region (relation only python fills)` and `L3 "indent-region" (relation literal)` |

## Every leak at the tip, with its fix

Numbered by source file; `file:lines` at the row's revision; `moves N` is the owning crate's moves.tsv row. A fix
"reword" means the work order's row says the builder writes the line in logical words (the words given), the row's
change becoming `rewritten` where it was `path-only` or `signature`.

### A. Language-only relations carried into the catalog (L1): move each to its language

1. `indent_region` (only python fills it; read by Ruff's `fragments/noqa-ranges.ryoql`) and `mention` (only rust fills
   it; read by two Tastemaker rules over Rust macros) are carried into `domain/relations` with the 78 shared relations:
   - #18 `crates/ryo/crates/relations/src/domain/relations/service.rs:20,340` (moves 43, 55)
   - #19 `crates/ryo/crates/relations/src/domain/catalog/service.rs:27,69` (moves 56)
   - #21 `crates/ryo/crates/relations/src/domain/relations/collections/relations.rs:32,57` (moves 82)
   - #25-#27 `.../collections/relations/indent_region/{item.rs:7,8,12,16,48, item_test.rs:3,27, constants.rs:7}` (moves 245-247)
   - #28-#30 `.../collections/relations/mention/{item.rs:1-55 (11 lines), item_test.rs:1,4,37, constants.rs:1,9}` (moves 281-283)
   - re-exported by outbound/language #52 `crates/ryo/crates/sdk/src/resources/languages/contract.rs:49,56` (moves 93)
     and named by the old SDK listing edges/sdk #40 `crates/ryo/crates/sdk/api.txt:202,247` (moves 6).

   **Fix** (domain/relations sheet section 2 and work order, outbound/language sheet 5a, the languages sheet, edges/sdk
   work order): the two relations leave the catalog (78 relations) and are declared by their language through the
   contract's designed path for a language's own relation, `WalkUseCase::named_declarations() -> &'static [FileRelation]` and
   `Fillers::named(.., NamedRequest, &mut dyn TableFill)` (outbound/language sheet 5a: "no language declares one" today, so this is
   its first user): `languages/python` declares `indent-region`, `languages/rust` declares `mention`; their item, test
   and constants files move to those crates (domain/relations moves 82, 245-247, 281-283 become `left-behind: to
   languages/<lang> (LEAK 29 Nov)`; rows 43, 55, 56 drop the two arms; outbound/language row 93 drops the two expected
   rows). Gate: the Ruff and Tastemaker rules that read them keep their answers (parity cells unchanged) and their cost
   through the named path is measured in the gate (the static `match` goes for these two only).
   Fallback if the named path costs more than the bar: keep both in the catalog renamed and described in logical words
   (an indentation-delimited block; a name inside an unparsed token tree), with two allowlist rows scoped to
   `domain/relations`; the script then says why each stays.

### B. Language and ecosystem words in engine code and docs (L1): reword

2. #10 `crates/ryo/crates/executor/src/finish.rs:4373` (domain/operators moves 701): "Rust's and Python's semantic
   relations are whole, TypeScript's ..." -> "a language whose semantic relations cover what it embeds ...".
3. #19 `crates/ryo/crates/relations/src/domain/catalog/service.rs:323` (domain/relations moves 59): the same sentence in a
   doc example -> the same logical words.
4. #20 `crates/ryo/crates/relations/src/domain/value_kind/types.rs:39` (moves 76): "JSON's `null`. TOML has no such value"
   -> "the value that says there is none; a format without one never writes it".
5. #22 `.../collections/relations/binding_resolution/constants.rs:12` (moves 115): "its Python lookup path" in the
   relation's `summary()`; the summary constants go with describe (DROPPED 29 Nov): the work order's row says
   `summary()` is left behind in every `constants.rs` row (moves 115 and its 79 twins), so no summary text is carried.
6. #23, #24 `.../format_specification/item.rs:38,40,46` and `constants.rs:12` (moves 225, 227): "f-string", "fstring"
   -> "an interpolated string" (the catalog already has `interpolated_string_literal`); constants.rs:12 is a
   `summary()`, gone with item 5.
7. #17 `crates/ryo/crates/relations/src/domain/relations/constants.rs:143,147,151,152,161,165,167` (moves 40) and #31
   `.../package_dependency/item.rs:61,65,66,82` (moves 293): column docs written as ecosystem examples (Poetry's and uv's
   `branch`, npm's `^4.6.0`, PEP 508, a go.mod `replace`, pnpm's `catalog:`) -> each column said once in logical words
   (the revision a dependency names; the requirement as written; what replaces the package); the per-ecosystem spellings
   move to each language's fill docs (languages/python, typescript, go, rust manifests items).
8. #46 `crates/ryo/crates/language/src/inbound/use_cases/parse/fixtures/expected.rs:46` (outbound/language moves 26):
   "the language's standard (Python's `ast.dump`)" -> "the language's standard's own dump".
9. #47 `.../parse/fixtures/findings.rs:41` (moves 26): "`input.go.mod` ... `go.mod`" -> "a file read by its whole name
   (`input.<name>`)".
10. #48, #49 `.../parse/fixtures/routes.rs:145`, `walked.rs:26` (moves 26) and #51 `.../walk/numbered.rs:299` (moves 66):
    "Rust token ...", "Rust writes it as a childless element" -> "a language may write a leaf as a token or as a
    childless element" (no language named).
11. #50 `crates/ryo/crates/language/src/domain/facts/types.rs:318` (moves 54): doc example `"an unread f-string"` ->
    `"an unread interpolated string"`.
12. #12 `crates/ryo/crates/query_language/src/domain/plan_lowering/fixtures.rs:2` (domain/plan moves 37): "Its JSON is
    the plan the Python passes (`pass_semi.py`, ...)" -> "the plan the prototype passes were run on" (the passes are the
    evidence scripts, cited by path in the sheet, not in the crate).
13. #33 `crates/ryo/crates/query_language/src/outbound/syntax/adapters/winnow/constants.rs:279` (domain/ryoql moves 178):
    the grammar's help example `kind in ["for", "async-for"]`, which `--help` and `explain` print -> neutral kinds,
    `kind in ["loop", "branch"]`.
14. #34, #35 `crates/ryo/cli/src/main.rs:3,8` (edges/cli moves 29), `crates/ryo/cli/src/output.rs:6` (moves 34): "as
    ruff and uv ship it", "as cargo, uv and ruff do" -> "as the common Rust command lines ship it" / "as cargo does".
    Same for #38 `crates/ryo/cli/tests/replay/main.rs:15,20` (moves 178).

### C. Engine tests written in one language's words (L1): neutral fixtures

15. #4 `crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/glob/item_test.rs:15,117,118,141,142,190`
    (domain/operators moves 71): `ANY_RUST`, `"**/*.rs"`, kinds `if-expr`, `match-expr`, `loop-expr` -> `ANY_SOURCE`,
    `"**/*.src"`, kinds `alpha-branch`, `beta-branch`, `gamma-loop`.
16. #6, #11 `crates/ryo/crates/operators/src/domain/words/service_test.rs:13` (moves 382) and
    `crates/ryo/crates/values/src/domain/words/service_test.rs:13` (moves 779, the same test twice): input
    `"HTTPServer2Go"` -> `"HTTPServer2Up"` (the case is the split at a digit, not the word).
17. #9 `.../run/use_case_test/text_map/test.rs:88` (moves 466): case name `span_between_answers_ecmascript_spans` ->
    `span_between_answers_utf16_spans` (what the case checks).
18. #15 `crates/ryo/crates/execution_domain/src/domain/kind_check/service_test.rs:172-302` (domain/plan moves 111, 11
    lines): fake languages `"rust"`, `"toml"` and kind `function-declaration` -> fake languages `"alpha"`, `"beta"` with
    made-up kinds; the expected texts change with them ("names no kind of alpha, beta").
19. #16 `crates/ryo/crates/executor/src/check_session/kinds_test.rs:17-53` (domain/programs moves 40): `fn toml()` and
    language `"toml"` -> `fn alpha()`, `"alpha"`.
20. #42 `crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:897,902,904,909` (inbound/lint moves 10, 13):
    the fake language's `extension: ".rs"` and paths `x.rs` -> `".alpha"`, `x.alpha`.
21. #43, #44 `crates/ryo/crates/core/src/inbound/use_cases/lint/acceptance.feature:13`, `acceptance.rs:78` (moves 48,
    49): `two_rust_files_and_a_text_file` with `a.rs`, `b.rs` -> `two_source_files_and_a_text_file`, `a.alpha`,
    `b.alpha` (the fake language's extension).
22. #45 `.../lint/fixtures/corpus.rs:190,276` (moves 59): "the Python provider's actual case run", "The Rust fixture
    parser" -> "a language's own case run", "the fixture parser".
23. #32 `crates/ryo/crates/query_language/src/outbound/syntax/adapters/winnow/adapter_test.rs:719,724` (domain/ryoql
    moves 177): the import module `"python/ruff/suppress"` -> `"pack/suppress"` (also L2).

### D. Linter and benchmark rule concepts (L2, L4): out of the Ryo crates

24. #41 `crates/ryo/crates/sdk/tests/validate_contract.rs:4,59,63,109-138` (edges/sdk moves 112): the validate oracle
    reads its 30 refusal cases from benchmark packs (`languages/{python,rust,typescript}/benchmarks/linters/*/rules/*/query.ryoql`,
    `crates/tastemaker/benchmarks/check/tests/fixtures/rules/*`) and their `benchmark.toml` module catalogs: a Ryo crate
    reading benchmark packs. **Fix** (edges/sdk work order, row 112 `rewritten`): each refusal row carries its own query
    text, reduced to the construct the refusal is about, in neutral words, under the SDK's `tests/fixtures/validate/`;
    the pack-reading form, if the owner keeps it as an oracle, moves to the benchmarks sheet (tools/benchmark), which
    may read packs.
25. #37 `crates/ryo/cli/tests/fixtures/replay/rules.rs:4,10,12,31,49,58` (edges/cli moves 163): the replay suite looks
    up rule definitions in the Tastemaker package's `benchmarks/rules/`. **Fix**: the replay suite reads only its own
    `tests/fixtures/replay-rules/` (already carried, moves 157) and the package's `rules/` and `specs/`; the benchmark
    lookup and its doc lines go.
26. #36, #39 `crates/ryo/cli/tests/fixtures/replay/fetch.rs:42`, `crates/ryo/cli/tests/replay/snapshot.rs:2` (moves 162,
    189): the replay snapshot fetches Ruff's repository as its corpus and the comments name it. **Fix**: the comments say
    "the pinned corpus"; which repository is pinned stays a fixture value (a corpus is an input, not a rule).
27. #5 `crates/ryo/crates/operators/src/domain/patterns/service_test.rs:17,23` (domain/operators moves 137): the regex
    case is Ruff's suppression comment, `" NOQA: E722, F401"` against `noqa: *E722` -> a neutral marker, `" MARK: A1, B2"`
    against `mark: *A1`.
28. #7, #8 `.../run/fixtures/edges.rs:91,116` and `.../graphs/worklist/cycles/test.rs:103` (moves 404, 433): the
    worklist lattice is described as "constructor-super's five lattice rows" and "constructor-super's transfer" ->
    "a five-row lattice" and "the transfer under test" (the lattice is generic; the rule stays in the Oxlint pack).
29. #53 `crates/ryo/crates/language/src/domain/decoded/service_test.rs:110,146,174,196` (outbound/language moves 97):
    cases introduced as "oxlint's `no-loss-of-precision` passes/failures (its cases at 662-682)" -> "decimal digits a
    binary64 gives back / does not give back"; the rule's cases stay in the Oxlint pack.
30. #14 `crates/ryo/crates/values/src/domain/finish_plans/types.rs:50,122` (domain/plan moves 86): doc examples
    `RuleId("F401")`, `RuleId("RUF100")` -> `RuleId("rule-a")`, `RuleId("rule-b")`.

### E. Relation names hard-coded in engine code (L3): read the catalog

31. #1-#3 application/screen: `crates/ryo/crates/executor/src/pair_summary.rs:546,554,563` (moves 37),
    `pair_summary/exact.rs:66,67,81` (moves 46), `first.rs:4,5` (moves 78); #10 domain/operators:
    `crates/ryo/crates/executor/src/finish.rs:606-609` (moves 594); #13 domain/plan:
    `crates/ryo/crates/query_language/src/domain/kind_check/service.rs:13` (moves 61). Each matches the strings
    `"syntax-tree"`, `"semantic-syntax"`, `"syntax-child"`, `"semantic-child"`, `"source-location"`, `"token-link"` to
    decide a relation is the tree, its children, its locations or its tokens. These are shared relations, not one
    language's, but the decision is the catalog's: **Fix** (the three work orders, each row's note): decide from
    `Catalog::fact_form(r)` (`NodeTable(extent)` for tree and child), `Catalog::kind_column(r)` (the kinded relations
    `KINDED` lists) and the relation's declared form, never its name; the tip's own Tastemaker rule
    `fact-reads-through-lookup` says the same for plan lowering. The column lists in exact.rs:66-81 come from
    `Catalog::columns(r)`.

## The allowlist (12 rows, in `ALLOW` at the top of `checks/leaks.py`)

Each row needs its check, term, crate, place and line to match; nothing else is excluded.

| # | Checks | Where | Why it is not a leak |
|---|---|---|---|
| 1 | L1-L4 | edges/cli, `crates/ryo/<file>` and `.cargo/`, `.config/` | a workspace file the command-line sheet carries (Cargo.toml, Cargo.lock, deny.toml, release-plz.toml, tastemaker.toml, README.md, clippy.toml): it lists every member, the languages and benchmarks among them; no crate's code |
| 2 | L1-L4 | `crates/ryo/tastemaker/**` | a Tastemaker rule, spec or template over Ryo's own sources, which are Rust: a host's query asset, not engine code |
| 3 | L1-L4 | `crates/ryo/docs/**` | the product's documentation (the language contract's guide, RyoQL's reference): prose naming the languages as worked cases |
| 4 | L2 | a line with `clippy::` or `[lints.clippy]` | the compiler's lints on Ryo's own code (`#[expect(clippy::too_many_arguments)]`), even where the pack has a rule of the same id |
| 5 | L1 | `json`, `toml` on a line naming `serde_json` or the `toml` crate | the crates Ryo reads and writes its own files with (cache, reports, configuration), not the language crates |
| 6 | L1 | `rust` on a line with `$RUST/` in a `.stderr` | a compile-fail fixture's expected compiler output: the toolchain's own source path |
| 7 | L1, L2 | `rust`, `html`, `clippy`, `blanket_clippy_restriction_lints` in a crate's `Cargo.toml` | the manifest's `[lints]` table and its comments: rustc, rustdoc and Clippy lints on Ryo's own code |
| 8 | L1 | `rust` on `Rust's own/panic/101`, a README's `` ```rust ``, "a Rust literal", "the Rust an `expected.rs`" | Rust as the language Ryo itself is written in |
| 9 | L1 | edges/cli and edges/sdk: the manifest, `src/languages.rs`, `build.rs`, tests, `frozen/`, fixtures | an edge links the languages (check-graph lets edges import languages; Tastemaker's one exception is `cli/src/languages.rs`); its end-to-end tests run linked languages, their manifests and ecosystems |
| 10 | L1 | edges/cli, a `feature = "<language>"` line | which linked language a build has, decided only at the edge |
| 11 | L1 | edges/cli, `json`, `markdown` | the command's `--format json|markdown` outputs, not the language crates |
| 12 | L1 | a sheet's Tastemaker `include = [..]` | a placement whose globs name Ryo's own Rust sources |

Note on row 9: the command line's replay suites `manifests_{go,npm,pnpm,bun,uv}.rs` (edges/cli moves 180-185) test what
one language's manifest reader says, through the binary. They are allowed as end-to-end tests of linked languages, but
by "tests live in the owning crate" each belongs with its language; worth a look when the languages sheet is revised.

## Not leaks, by design (checked, no row needed)

- The 78 shared relations of the catalog: the engine owns the concepts and every language fills them (Tastemaker
  `no-language-names` "why"); a relation filled by one language today is shared when another answers `NotYetRead`.
- Ryo's own types whose names match a kind spelling (`NameRef`, `TypeName`, `ParameterName`, `ImportDeclaration`,
  `Expr::NotIn`, `table_row`): kinds are matched only as string literals, where a query or test writes them.
- Briefs' gate lines ("start-up for Python, TypeScript and Rust", `RUF100`'s lowering): measurements, read only for
  one-language relations and kinds.

## Checks run (29 Nov)

After the fixes: `checks/leaks.py` prints nothing (exit 0); `--plant`: 3 of 3 caught. Before them: 295 leak lines (all above).
No listing changed, so `stub-workspace.py` and the cold type-check were not re-run. `check-quotes.py` (1,666 quotes, 0
failures), `check-types.py` (710 types, 0 defined twice), `check-graph.py` (21 sheets, 0 failures), `check-plain.py` (0),
`coverage.py` (13,719 tip files, 0 failures): all pass.
