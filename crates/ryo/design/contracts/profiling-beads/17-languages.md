# ryo-fmx3.1.13.23.4.166.17: languages (the nine: python, typescript, rust, go, html, css, markdown, json, toml)

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

OWNS: "One crate per language (python, typescript, rust, go, html, css, markdown, json, toml). Each one recognises its
files, parses them with its parser library, writes the tree, fills the catalog's facts, and reads its manifests."
(languages/summary.md:3-4)

INJECTED TODAY:
- `pub fn ryo_<language>::linked() -> ryo_language::LanguageConnection` (languages/api.txt:44-49, :68-70): takes nothing; it is the language's own composition: inside it builds and injects its syntax port, manifest readers, notes codec and (python) module context, and (rust) its job scheduler, as build 139 does (python crates/ryo/languages/python/src/lib.rs:34-64).
- `pub fn ryo_python::linked_with_settings(ryo_python::settings::parser_settings::value::PythonParserSettings) -> ryo_language::LanguageConnection` (languages/api.txt:50).
- Behind `fixtures`: `pub fn ryo_<language>::fixtures::walk() -> impl WalkUseCase`, `pub fn ryo_python::fixtures::walk_with_settings(PythonParserSettings) -> impl WalkUseCase` (languages/api.txt:89), and the project fixtures (`pep621`, `pip`, `pipenv`, `poetry`, `uv`, rust's `project`).

The rule this file holds: no Ryo crate names a language, and a language crate keeps no profiling code of its own. A
language takes the kit through its `linked` (its connection's construction) and hands it to `link!`; every per-file,
per-fill and per-project point is placed once by `ryo_language` (`12-language.md`) for all nine. A language crate calls
the kit only at the seven `LanguagePoint` variants whose work exists only inside its walk or project reader (`WalkSyntax`,
`WalkTree`, `WalkModel`, `WalkRecognize`; `ProjectContext`, `ProjectManifest`, `ProjectSpread`). The point names are
`ryo_language`'s and name no language; the kit records which language through the connection it was entered under.

## Parts (one row each; every candidate considered, including the ones that stay private)

Rows common to all nine first, then one row per language where it differs.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| all nine: walk, consume, token words, notes, fills, projections, named, render, project resolve, project rows | placed in ryo_language (12-language.md), e.g. crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:118-142 | file / relation per file / run | point | `language.walk`, `language.fill.<relation>`, .. (bead .12): no line in a language crate | as bead .12 | L26, L27 |
| all nine: the parser library (syntax port) | crates/ryo/languages/python/src/inbound/contracts/walk/contract.rs:29-34 (`WalkPorts.syntax: Arc<dyn SyntaxPort>`) and each language's `WalkPorts` | file | inject (swappable) | already: the language's own `SyntaxPort`, built in its `linked` and held in `WalkPorts` (one `dyn` call per file, decision 5) | - | L26 |
| all nine: each tree element written inside the syntax adapter | e.g. crates/ryo/languages/go/src/outbound/syntax/adapters/tree_sitter_go/adapter.rs:367 | element | none: per-element | - | - | L26 |
| all nine: one `Fillers::<relation>` row written | e.g. crates/ryo/crates/language/src/domain/fillers/types.rs:282-300 (the writer every fill writes through) | row | none: per-row | - | - | L27 |
| all nine: recognising a path (`recognizes`) | crates/ryo/languages/python/src/inbound/contracts/walk/contract.rs:69-71 | element (path x language) | none: per-element | - | - | - |
| python: parse and lexical tree (ruff_python_parser, with the engine's visit called from its callback) | crates/ryo/languages/python/src/inbound/contracts/walk/contract.rs:178-181 | file | point | `language.walk.syntax` (`LanguagePoint::WalkSyntax`); self time excludes the nested `language.consume` | out: elements written | L26 |
| python: string annotations read as type expressions (`type_hosts`) | crates/ryo/languages/python/src/inbound/contracts/walk/contract.rs:164 (body :185-215) | file (each time the walk asks) | point | `language.walk.model` (`LanguagePoint::WalkModel`) | in: strings examined | L26 |
| python: manifests read (pep621, uv, poetry, pip, pipenv) | crates/ryo/languages/python/src/inbound/contracts/project/contract.rs:308 (readers composed at crates/ryo/languages/python/src/lib.rs:46-54) | run | point | `language.project.manifest` (`LanguagePoint::ProjectManifest`) | out: manifests read | - |
| python: one file's note decoded | crates/ryo/languages/python/src/inbound/contracts/project/contract.rs:325-335 | element (per project file, inside the resolve point) | none: per-element | - | - | - |
| python: module context below the root (filesystem) | crates/ryo/languages/python/src/inbound/contracts/project/contract.rs:347; adapter crates/ryo/languages/python/src/outbound/module_context/adapters/filesystem/adapter.rs:46 | run | point | `language.project.context` (`LanguagePoint::ProjectContext`) | out: files consulted (`consulted.len()`, contract.rs:388) | L41 |
| python: module context, manifest readers, notes codec | crates/ryo/languages/python/src/lib.rs:46-62 | run | inject (swappable) | already: `ProjectContract::new(adapters, notes, module_context)` inside `linked` | - | - |
| typescript: embedded script search (`stretches`, `recognized`) | crates/ryo/languages/typescript/src/inbound/contracts/walk/contract.rs:111-112 | file | point | `language.walk.recognize` (`LanguagePoint::WalkRecognize`) | - | L26 |
| typescript: parse and tree (oxc) | crates/ryo/languages/typescript/src/inbound/contracts/walk/contract.rs:121-124 | file | point | `language.walk.syntax` | out: elements written | L26 |
| typescript: project reader | crates/ryo/languages/typescript/src/inbound/contracts/project/contract.rs:71 | run | point | `language.project.resolve` (placed by ryo_language's `LinkedProject`, no line here) | - | - |
| rust: parse into the tape (ra_ap_syntax) | crates/ryo/languages/rust/src/inbound/contracts/walk/contract.rs:84-87 | file | point | `language.walk.syntax` | - | L26 |
| rust: tape replayed into the tree | crates/ryo/languages/rust/src/inbound/contracts/walk/contract.rs:89-93 | file | point | `language.walk.tree` (`LanguagePoint::WalkTree`) | out: elements written | L26 |
| rust: project jobs spread on the caller's pool | crates/ryo/languages/rust/src/inbound/contracts/project/contract.rs:113 | run (one spread per resolve) | point | `language.project.spread` (`LanguagePoint::ProjectSpread`) | in: jobs | L10 |
| rust: one project job | crates/ryo/languages/rust/src/inbound/contracts/project/contract.rs:108-109 | element (per crate manifest job) | none: per-element | - | - | - |
| rust: the job scheduler | crates/ryo/languages/rust/src/inbound/contracts/project/contract.rs:76-80; crates/ryo/languages/rust/src/outbound/job_scheduling/factory.rs:8 | run | inject (swappable) | already: `ProjectContract::new(.., scheduler: Arc<dyn JobSchedulingPort>)` inside `linked` (scheduler decision 5: stays the language's) | - | - |
| go: `go.mod` read by the language, or the parse (tree-sitter-go) | crates/ryo/languages/go/src/inbound/contracts/walk/contract.rs:72-76 | file | point | `language.walk.syntax` | - | L26 |
| go: field roles classified over the written tree | crates/ryo/languages/go/src/inbound/contracts/walk/contract.rs:80-82 | file | point | `language.walk.tree` | out: elements classified | L26 |
| go: project reader (gomod) | crates/ryo/languages/go/src/inbound/contracts/project/contract.rs:111 | run | point | `language.project.resolve` (ryo_language's `LinkedProject`) | - | - |
| html: parse and tree (swc_html_parser) | crates/ryo/languages/html/src/inbound/contracts/walk/contract.rs:65 | file | point | `language.walk.syntax` | - | L26 |
| css: parse and tree (cssparser) | crates/ryo/languages/css/src/inbound/contracts/walk/contract.rs:42-45 | file | point | `language.walk.syntax` | - | L26 |
| markdown: parse and tree (pulldown_cmark) | crates/ryo/languages/markdown/src/inbound/contracts/walk/contract.rs:42-45 | file | point | `language.walk.syntax` | - | L26 |
| json: parse and tree (jsonc_parser) | crates/ryo/languages/json/src/inbound/contracts/walk/contract.rs:42-45 | file | point | `language.walk.syntax` | - | L26 |
| toml: parse and tree (toml_parser) | crates/ryo/languages/toml/src/inbound/contracts/walk/contract.rs:49-52 | file | point | `language.walk.syntax` | - | L26 |
| html, css, markdown, json, toml: project reader (answers absent) | crates/ryo/languages/html/src/inbound/contracts/project/contract.rs:35 (css :41, markdown :41, json :35, toml :42) | run | point | `language.project.resolve` (ryo_language's `LinkedProject`; no line here) | - | - |

## Constructors after

```
pub fn ryo_css::linked<I: ryo_language::Instruments>(I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: the kit through the connection's construction: `link!(name, walk: .., project: .., instruments: instruments)`, its walk's `WalkPorts` holding a clone; was `linked()`]
pub fn ryo_go::linked<I: ryo_language::Instruments>(I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: as css]
pub fn ryo_html::linked<I: ryo_language::Instruments>(I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: as css]
pub fn ryo_json::linked<I: ryo_language::Instruments>(I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: as css]
pub fn ryo_markdown::linked<I: ryo_language::Instruments>(I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: as css]
pub fn ryo_python::linked<I: ryo_language::Instruments>(I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: as css; the project contract holds a clone too (manifest and context points)]
pub fn ryo_python::linked_with_settings<I: ryo_language::Instruments>(ryo_python::settings::parser_settings::value::PythonParserSettings, I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: as linked]
pub fn ryo_rust::linked<I: ryo_language::Instruments>(I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: as css; the project contract holds a clone (spread point)]
pub fn ryo_toml::linked<I: ryo_language::Instruments>(I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: as css]
pub fn ryo_typescript::linked<I: ryo_language::Instruments>(I) -> ryo_language::LanguageConnection  [changed: PROFILING-DI 29 Nov: as css]
pub fn ryo_<language>::fixtures::walk<I: ryo_language::Instruments>(I) -> impl ryo_language::inbound::use_cases::walk::interface::WalkUseCase  [changed: PROFILING-DI 29 Nov: all nine; tests pass `ryo_language::Kit::all_off()`, the provider bench passes the real kit]
pub fn ryo_python::fixtures::walk_with_settings<I: ryo_language::Instruments>(ryo_python::settings::parser_settings::value::PythonParserSettings, I) -> impl ryo_language::inbound::use_cases::walk::interface::WalkUseCase  [changed: PROFILING-DI 29 Nov]
pub fn ryo_python::fixtures::contracts::{pep621, pip, pipenv, poetry, uv}<I: ryo_language::Instruments>(I) -> impl ryo_language::inbound::use_cases::project::interface::ProjectUseCase  [changed: PROFILING-DI 29 Nov: five lines, one each]
pub fn ryo_rust::fixtures::contracts::project<I: ryo_language::Instruments>(I) -> impl ryo_language::inbound::use_cases::project::interface::ProjectUseCase  [changed: PROFILING-DI 29 Nov]
```

Private, each crate: `WalkPorts<I> { .., instruments: I }` and the project contract's `new(.., instruments: I)` (python,
rust); the walk struct becomes `<Language>Walk<WalkPorts<I>>`. `ryo_language::Instruments` is the re-export of
`ryo_measure::Instruments` (bead .12), so a language still depends on `ryo_language` alone (decision 4 (a), language
decision 8).

## Traits added

None.

## Composition (the edge)

```rust
// product and every gate image
let instruments: ryo_measure::AllOff = ryo_measure::Kit::all_off();
let languages = ryo_language::Languages(vec![
    ryo_python::linked(instruments.clone()), ryo_typescript::linked(instruments.clone()), ryo_rust::linked(instruments.clone()),
    ryo_go::linked(instruments.clone()), ryo_html::linked(instruments.clone()), ryo_css::linked(instruments.clone()),
    ryo_markdown::linked(instruments.clone()), ryo_json::linked(instruments.clone()), ryo_toml::linked(instruments.clone()),
]);
// the Ruff benchmark: ryo_python::linked_with_settings(settings, instruments.clone())

// the *_metered images: the same nine lines over
let instruments = profile_tools::all_on(); // Kit::all_on()
```

## Points (the crate's point type, api.txt form)

None of its own: a language enters `ryo_language::LanguagePoint::{WalkSyntax, WalkTree, WalkModel, WalkRecognize,
ProjectContext, ProjectManifest, ProjectSpread}` (bead .12's listing). Where each language enters which:

| Language | Walk points it places | Project points it places |
|---|---|---|
| python | `WalkSyntax`, `WalkModel` | `ProjectManifest`, `ProjectContext` |
| typescript | `WalkRecognize`, `WalkSyntax` | none |
| rust | `WalkSyntax`, `WalkTree` | `ProjectSpread` |
| go | `WalkSyntax`, `WalkTree` | none |
| html, css, markdown, json, toml | `WalkSyntax` | none |

## Landing-gate lines

- python `language.walk.syntax`, `language.walk.model` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- typescript `language.walk.recognize`, `language.walk.syntax` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff (no typescript there: also on hono, `vec_ts`).
- rust `language.walk.syntax`, `language.walk.tree` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff (no rust there: also on ripgrep, `vec_rust`).
- go, html, css, markdown, json, toml `language.walk.syntax`, go `language.walk.tree` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff (their own files run only in their provider benches: the bench at N and 4N no worse than build 139's).

## Removed profiling code

- profiling.md section 6.2, row "languages (nine)": "metered through outbound/language's `LanguageConnection::metered`" goes; there is no decorator under B.
- Nothing else: no language crate's pages carry `Profile`, a ledger call, an attribute, a `Timed` wrapper or a measure import; at the tip no language crate calls a clock (`git grep -l -E 'Instant::now|cpu_time|RYO_X_|thread_cpu|tracing::' 2a207464c -- crates/ryo/languages` outside tests and benches prints nothing).

## Done when

- languages/api.txt carries the lines of "Constructors after".
- In each of the nine crates, `grep -rn -E 'Instruments|enter\(|leave\(' src` hits only `linked`, `WalkPorts`, the project contract (python, rust) and the points of the table above; `grep -rn -E 'Instant|cpu_time|tracing::span' src` prints nothing.
- Each language's conformance test runs its walk with a counting kit and finds its `WalkSyntax` point once per file (and its other points of the table), under `language.walk`.
- `for L in css go html json markdown python rust toml typescript; do cargo bench -p idiomatic-sh-ryo-$L --bench provider --no-run || echo "FAIL $L"; done` prints no FAIL line (the bench passes the real kit).
- Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, release `ryo`.
- Tastemaker rules that hold these crates: `service-takes-instruments` (each language's walk and project contract take `I` through their construction; no language builds a kit), `instruments-composed-at-edge` (no language depends on `profile_tools`; no real tool named), `no-local-timing` (no clock, allocator counter, span or profiler call in a language crate). `measure-is-pure` and `every-tool-has-off` hold domain/measure.
- Each landing-gate line above holds with `PRICE_BY_CRATE=1`.

## Not checked

- Whether the kit should carry the language's name into a point (so `language.walk.syntax` splits by language in the METER output) through the `LanguageConnection` or through the kit's own context is domain/measure's to settle; without it the split is by crate out of process only (Callgrind by crate).
- Python's parser callback calls the engine's visit (contract.rs:163-181): `language.walk.syntax` holds `language.consume` nested; the subtraction is the kit clock's self time, not tried.
- The language-crate names of the walk structs (`PythonWalk<WalkPorts<I>>`, ..) and the project contracts' `new` are private and not on a listing; their exact shape is the builder's.
- The six languages without a gate image are measured only through their provider bench; no instruction count taken for any.
