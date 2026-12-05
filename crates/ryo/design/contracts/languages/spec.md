# languages: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.22 | the spec work for these crates (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.20 | the crates' build | open |

## 1. Purpose

`languages` is nine crates, one per language: python, typescript, rust, go, html, css, markdown, json and toml (package
`idiomatic-sh-ryo-<lang>`, library `ryo_<lang>`). Each owns the facts of its one language: how its files are recognised,
parsed by its parser library, walked into the tree, filled into the catalog's relations, and how its manifests are read.
Each implements outbound/language's two use cases, `WalkUseCase` and `ProjectUseCase`, once and privately; an edge
reaches a language through `register(I, registrar)` or `linked(I)` . They are separate crates so that each language is
one thing with its own
parser dependencies, and so that a language change (a fill, a walker, a rule pack in its benchmark folder) lands inside
one crate alone. A language depends on `ryo_language` alone and never names the SDK, the linter or the query engine.

## 2. Scope

| In | Out |
|---|---|
| recognising a language's files and parsing them with its parser library | the walk and project contracts themselves, `link!`, `fills!`, `reads!` (outbound/language) |
| writing the tree through `ryo_tree::TreeWrite` and the store's inherent writer calls | the tree, `FileTree`, `KindSet`, the tree calls (domain/tree) |
| filling the catalog's relations through `Fillers` and `FillItem` | the catalog's shared relations (domain/relations) |
| reading manifests (python, typescript, rust, go) through `ProjectUseCase` | scheduling files and running rules (application/execute, inbound/lint) |
| the two relations one language alone fills: python's `indent-region`, rust's `mention`, each a named relation of its language (owner D2) | the run's dictionary (domain/symbols) |
| composing its own parser, manifest readers, notes codec, module context (python) and job scheduler (rust) inside `linked` | building a measuring adapter or naming a real tool (edges, outbound/profile) |
| private provider test and benchmark support | collecting the nine into the list the lint crate takes (the edges) |
| restoring the allocation test and the provider bench in all nine | the linter benchmarks' harness code (benchmarks) |

## 3. Definitions

| Term | Meaning |
|---|---|
| the walk | a language's implementation of `WalkUseCase` with `Fillers`: one pass per file that writes the tree and fills relations on demand. |
| the project reader | a language's implementation of `ProjectUseCase`: reads manifests and answers repository-wide facts. |
| `ParseContract` | build 139's third per-file contract in each language; it only wrapped the walk again and drifted from it. It is dropped. |
| `linked` | the one constructor of a language: `linked<I: ryo_language::Instruments>(I) -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError>`, made by `ryo_language::link!`. |
| `NumberedWalk` | outbound/language's wrapper that hands the engine the numbered column visit; `link!` wraps each walk in it once. |
| fill | one `Fillers::<relation>` call that writes a relation's columns for one file. |
| named relation | a relation one language alone declares (`WalkUseCase::named_declarations`) and fills (`Fillers::named`). |
| frozen routes | each language's `tests/routes` tables: row counts and digests of every relation it fills, recorded at build 139. |
| conformance | each language's catalog rows compared with its hand-written `expected.rs` fixtures (python 52, typescript 35, rust 25, go 23, html 12, markdown 12, json 11, toml 11, css 10; python's `indent-region` and rust's `mention` fixtures leave conformance for their service tests). |
| husk | a file holding only a comment; 96 of them (43 tests) are not carried. |
| the kit | the injected measuring adapter `I: ryo_language::Instruments` (the re-export of `ryo_measure::Instruments`, whose trait carries `Clone + Send + Sync + 'static`); `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| B133 | commit f0219b3b3, cited for tests and benches that existed only there. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| language (every relations, table, symbols, operators, tree and measure name through `ryo_language`'s re-exports) | each language's parser libraries at build 139's versions (python ruff_python_parser; typescript oxc; rust ra_ap_syntax; go tree-sitter-go; html swc_html_parser; css cssparser; markdown pulldown-cmark; json jsonc-parser; toml toml_parser; full list in brief.md section 3 item 1) | edges/sdk, edges/cli, the lint images, the three linter benchmarks, Tastemaker | file |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// none of its own: each language implements outbound/language's two use cases, privately
impl ryo_language::inbound::use_cases::walk::interface::WalkUseCase for PythonWalk<WalkPorts<I>> { /* with Fillers, through ryo_language::fills! */ }
impl ryo_language::inbound::use_cases::project::interface::ProjectUseCase for ProjectContract<E> { /* manifest-form ryo_language::reads! */ }
```

### 5.2 Ports (what the crate needs or implements)

```rust
// The private product bodies implement the contracts recorded per provider in api.txt.
// Each supplies FillItem. Python declares keyed fills. Only Python, Rust and TypeScript implement IdentifierTest.
// Python, Go, Rust and TypeScript declare manifest items. Expected fixture rows are private to the provider tests.
// Each calls, privately, the author library (Builders, Decoded, ElementReads, ExpansionMarks, Files, Flow, Keys, Names,
//   Notes, ProjectContext, Shapes, SymbolTable, Targets, Trees, Connection) and ryo_tree::tree_write::interface::TreeWrite.
// Crate-internal ports stay crate-internal: SyntaxPort (all nine), NotesPort, ManifestReadingPort, rust's JobSchedulingPort, ..
```

### 5.3 Factories (how an edge builds it)

```rust
// in each of the nine: ryo_css, ryo_go, ryo_html, ryo_json, ryo_markdown, ryo_python, ryo_rust, ryo_toml, ryo_typescript

/// Links the language: builds its walk (wrapped once in NumberedWalk by link!) and its project reader, with its own
/// parser, manifest readers and notes codec inside, and hands the measuring kit on. Takes the kit (InstrumentsOff in
/// default builds); returns the connection the lint crate's language list holds, or `FixedNamesError` when the
/// language's fixed names repeat or one is empty (outbound/language decision 13). Called once per run, at start-up.
/// The kit's trait is `'static` (domain/measure), so the walk holding a clone goes into the connection with no bound
/// written here.
pub fn linked<I: ryo_language::Instruments>(instruments: I)
    -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError>;

/// Give the provider's concrete walk and project to the caller's registrar after checking fixed names.
pub fn register<I: ryo_language::Instruments, R: ryo_language::LanguageRegistration>(instruments: I, registrar: &mut R)
    -> Result<R::Registered, ryo_language::FixedNamesError>;

/// Register Python with the target version selected by the caller.
pub fn register_with_settings<I: ryo_language::Instruments, R: ryo_language::LanguageRegistration>
    (settings: PythonParserSettings, instruments: I, registrar: &mut R) -> Result<R::Registered, ryo_language::FixedNamesError>;

/// Python only: links Python parsing the version a caller picks (a benchmark sets its target version this way).
/// Takes the parser settings and the kit; returns the same connection as linked, which is this with the defaults.
pub fn linked_with_settings<I: ryo_language::Instruments>(settings: PythonParserSettings, instruments: I)
    -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError>;

```

### 5.4 Key types

```rust
// python only, in ryo_python::settings

/// The Python version the parser reads, handed to linked_with_settings; Latest is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PythonTargetVersion {
    /// Python 3.7.
    Py37,
    /// Python 3.8.
    Py38,
    /// Python 3.9.
    Py39,
    /// Python 3.10.
    Py310,
    /// Python 3.11.
    Py311,
    /// Python 3.12.
    Py312,
    /// Python 3.13.
    Py313,
    /// Python 3.14.
    Py314,
    /// Python 3.15.
    Py315,
    /// The newest version the parser knows; what linked uses.
    #[default]
    Latest,
}

/// The parser's settings (in settings::parser_settings::value): the target version, held privately; copied into the
/// walk and the parser port, and `Default` is the `Latest` version `linked` uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PythonParserSettings { /* private field */ }

impl PythonParserSettings {
    /// Builds the settings for one target version. Takes the version; returns the settings.
    pub const fn new(version: PythonTargetVersion) -> Self;
}

// all listed public declarations
```

### 5.5 Contract checks

Each of the nine implements `WalkUseCase` (with `Fillers`) and `ProjectUseCase`, which outbound/language ships the
checks for (its spec 5.5, `idiomatic-sh-ryo-language-test`, library `ryo_language_test`). Each language adds the
checks crate as a dev-dependency only (never on the `IMPORTS:` line) and runs `connection_cases!` once, in
`src/inbound/use_cases/walk/use_case_test.rs`, which holds the walk and, through the connection, the project reader:

```rust
ryo_language_test::connection_cases!(crate::linked(QuietKit).expect("fixed names"), samples);
```

`QuietKit` is the crate's local no-op measuring kit. The first argument builds the language's own
`LanguageConnection`, so the checks reach its private walk and project types through the contract. The second is the
language's own sample sources, the same promises for every language and its own files: `samples` is a list that
`use_case_test.rs` builds itself, the (path, bytes) pairs of the source files under the crate's `tests/fixtures/`, so
the language adds no module and no public name for it.

| Language | Implementing types | Call in | Samples live in |
|---|---|---|---|
| Python | ryo_python's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types | `idiomatic-sh-ryo-python/src/inbound/use_cases/walk/use_case_test.rs` | `idiomatic-sh-ryo-python/tests/fixtures/` (its tests/fixtures/allocation/ and the relations folders) |
| TypeScript | ryo_typescript's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types | `idiomatic-sh-ryo-typescript/src/inbound/use_cases/walk/use_case_test.rs` | `idiomatic-sh-ryo-typescript/tests/fixtures/` |
| Rust | ryo_rust's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types | `idiomatic-sh-ryo-rust/src/inbound/use_cases/walk/use_case_test.rs` | `idiomatic-sh-ryo-rust/tests/fixtures/` |
| Go | ryo_go's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types | `idiomatic-sh-ryo-go/src/inbound/use_cases/walk/use_case_test.rs` | `idiomatic-sh-ryo-go/tests/fixtures/` |
| HTML | ryo_html's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types | `idiomatic-sh-ryo-html/src/inbound/use_cases/walk/use_case_test.rs` | `idiomatic-sh-ryo-html/tests/fixtures/` |
| CSS | ryo_css's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types | `idiomatic-sh-ryo-css/src/inbound/use_cases/walk/use_case_test.rs` | `idiomatic-sh-ryo-css/tests/fixtures/` |
| Markdown | ryo_markdown's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types | `idiomatic-sh-ryo-markdown/src/inbound/use_cases/walk/use_case_test.rs` | `idiomatic-sh-ryo-markdown/tests/fixtures/` |
| JSON | ryo_json's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types | `idiomatic-sh-ryo-json/src/inbound/use_cases/walk/use_case_test.rs` | `idiomatic-sh-ryo-json/tests/fixtures/` |
| TOML | ryo_toml's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types | `idiomatic-sh-ryo-toml/src/inbound/use_cases/walk/use_case_test.rs` | `idiomatic-sh-ryo-toml/tests/fixtures/` |

Walk and project facts of one language (its rows, kinds, absence reasons, manifest rows, `uses_project`) stay in that
language's own tests (`walk_behavior`, `project_behavior`, conformance, routes); the checks hold only what every
language promises. A new tenth language is accepted when its `connection_cases!` call passes.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-LANGUAGES-1 | A language MUST be reached through `register(I, registrar)` or `linked(I)` (python also `linked_with_settings(PythonParserSettings, I)`); `walk()` MUST NOT be on the product surface. | listing check (api.txt, `cargo public-api`); Tastemaker `idiomatic.ryo/language (one way in)` |
| REQ-LANGUAGES-2 | Each language MUST implement the walk and the project reader once, as outbound/language's `WalkUseCase` and `ProjectUseCase`; `ParseContract` MUST NOT exist. | tests `walk_behavior`, `project_behavior`; conformance and frozen routes |
| REQ-LANGUAGES-3 | A language MUST import `ryo_language` alone among Ryo crates and MUST NOT name the SDK, the linter or the query engine. | `cargo tree` prints `idiomatic-sh-ryo-<lang>` and `idiomatic-sh-ryo-language` only; Tastemaker `language-dependencies` |
| REQ-LANGUAGES-4 | Rows and the tree MUST be written through generic and concrete calls: no `&mut dyn Rows` in a fill path (the 45 hand-written lines become generic), one provider entry per file, one fill per demanded relation, C pool takes and C column submissions for C columns, zero dynamic calls per row or tree element; a walk MUST allocate no more than its parser library alone on the same sample. | test `a_fill_crosses_once_per_column_and_never_per_row`, `a_second_files_fill_allocates_no_column`, `paired allocation comparison` (each sample's walk against the parser alone, through `dhat`) |
| REQ-LANGUAGES-5 | What each language fills MUST NOT change: the same facts and rows as build 139; `indent-region` and `mention` are filled by python and rust as named relations of their language with the same rows (owner D2: "2. no fix it right now"). | conformance, frozen routes, the `indent_region` and `mention` service tests; gate findings and parity, the Ruff suppression cell on dagster (gate-outcome.md) |
| REQ-LANGUAGES-6 | Fillers::render MUST borrow one RenderRequest and return one RenderOutcome, keep build 139's text and keep its unprovable reason by number (`RenderReason::from(u8::from(reason))`). | `render_in_request_order` (duplicate and empty inputs); findings and parity (Ruff rules over `render-syntax`) |
| REQ-LANGUAGES-7 | The moved code MUST compile under build 139's lint tables with no `#[allow]` or `#[expect]`. | brief.md B1 and the clippy check of BUILD.md section 7; sheet.md 5x lists the 141 sites |
| REQ-LANGUAGES-8 | Python MUST skip five child probes per root only for an Absent parent directory; probe Unknown and preserve membership across roots. | absent_parent_skips_child_probes; fastapi one-worker CPU beyond NF |

## 7. Behaviour

```gherkin
Feature: link a language

  Scenario: an edge links a language
    Given the test target’s local no-op measuring kit
    When the edge calls ryo_go::linked(instruments)
    Then it gets a LanguageConnection whose walk is wrapped once in NumberedWalk
    And no second walk is built

  Scenario: a caller picks the Python version
    Given PythonParserSettings::new(PythonTargetVersion::Py312)
    When it calls ryo_python::linked_with_settings(settings, instruments)
    Then the connection parses Python 3.12
    And ryo_python::linked(instruments) is the same as linked_with_settings with the default settings (Latest)

Feature: walk a file

  Scenario: python uses the project
    Given the python walk
    When the engine asks uses_project
    Then the answer is ProjectUse::Reads
    And the other eight answer false

  Scenario: the rows are unchanged
    Given a language's conformance fixtures and frozen routes recorded at build 139
    When the language's walk fills every relation it declares
    Then every row equals its expected.rs row
    And every frozen count and digest is unchanged
    And only IndentRegion and Mention change keys to indent-region and mention

  Scenario: a relation only one language fills
    Given the python walk
    When the engine asks named_declarations
    Then the answer is [INDENT_REGION]
    And Fillers::named fills indent-region with the rows build 139 filled
    And a language without a named relation answers Err(WalkError::Unsupported) from named

  Scenario: no per-row crossing
    Given a fill of one relation over one file
    When it writes N rows
    Then the fill takes one pool buffer and submits it once per column and never per row
    And a second file's fill allocates no new column

Feature: test support

  Scenario: a fixture walk
    Given the provider’s private walk fixture
    When its test calls crate::fixtures::walk(QuietKit)
    Then it gets the css walk with its type fixed at build time

  Scenario: the walk allocates as the parser does
    Given the allocation test with dhat as the global allocator
    When the local allocation test measures paired provider and parser traversals of the same file
    Then each sample’s walk allocates no more blocks than the same read_tree traversal with its discard writer
    And the Python reference charges the configured Ruff parse, ordered diagnostics, annotation visits and boxed parse

Feature: render

  Scenario: python renders one request
    Given render requests for three nodes, one of a form the tree does not prove
    When the caller renders each request separately with the file dictionary
    Then the answer has three outcomes in request order
    And a rendered text is a TextId in those words
    And the unprovable one is Unsupported(RenderReason(24))

  Scenario: a python fixture declares no target version
    Given a Py312 connection and a fixture with no target version
    When configuration::select reads it
    Then Inherit reuses the supplied Py312 connection
```

| Naming and path recognition | Named match / other | Inferred match / other |
|---|---|---|
| Python | Reads / Reads | Reads / Declines |
| Go, Rust, HTML, TypeScript (matching includes supported embedded paths) | Declines / Declines | Reads / Declines |
| CSS, JSON, Markdown, TOML | Reads / Declines | Reads / Declines |

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 3: a loss build 139 carries (fastapi +12%, dagster +16 to +27%): every fill whole, as build 139 (outbound/language decision 12, mechanisms.md M49) | python's fills | `FactSource::fill(.., &Demand, ..)`; `FillItem::fill(file, words, rows)` takes no demand |
| row 4: the project environment only for a language that uses it (+25% CPU without) | python's walk answers `uses_project` `true` | the walk's metadata |
| row 5: the nine on the numbered column visit (Go 15.78 -> 14.40 CPU-s; hono 1.38 -> 1.29 s) | each walk, wrapped once by `link!` in `NumberedWalk` | `WalkUseCase`; generic `Rows` |
| row 12: fill on first use, per relation | each `Fillers::<relation>` called at most once per relation per file | `FactSource::fill` |
| row 24: one provider call per file (dagster 13.18 -> 12.33) | each language's `Fillers::File` view, built once per file and lent to every fill | `FileTree` is `Sync` |
| rows 31 and 44: binding and name fills; one parse per file (nine rules 1.82 -> 0.87 s; Django 32.46 -> 28.08) | python `domain/binding_facts`, its helpers made generic | generic `Rows` |
| row 33: child ids placed by parent; one-pass walker (first half 1.83 -> 0.70) | python `adapters/ruff_python_parser/writer/service.rs`, through the tree writer's inherent calls `set_syntax_acceptance`, `diagnose_with_metadata`, `embed`, never `dyn` | the tree's writer |
| row 39: native reads as columns; texts to symbol ids (Django 16.29 -> 13.93) | fills intern in the file dictionary; the store's lent-column read translates through the word cache | Django instructions at build 139's or better |
| row 45: 21 rules as per-candidate checks (19.93 -> 15.00) | rule text in `python/benchmarks/linters/ruff/rules/` | untouched |
| row 56: Python answers token_link and annotation_evaluation; the other eight answer NotYetRead for both except TypeScript annotation_evaluation (NoSuchConstruct) | those fills' columns, unchanged | the catalog relations |

| Mechanism it must not change | Why |
|---|---|
| M10: the language facts a load needs | owner bind once per compatible load and selected language before workers (upgrades §§2, 4) |
| M13: a language's words and the run's (REVERT) | the per-file `Dictionary` layer over the language's base |
| M42: the per-file walk (RELOCATE) | one walk per file; the second contract goes |
| M43: the tree's home (RELOCATE) | the tree is domain/tree's |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions of each `ryo_<lang>` crate of at least 1% of the total | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less |
| G1 program total | the same five | +0.2% or less |
| G3 allocator calls | the same five | +0.5% or less |
| bar cells: dagster, Django, pandas, fastapi (python); hono, vite (typescript); ripgrep, clap (rust): CPU one worker, peak one worker, ten-worker wall | fresh reference medians and measured self floors | `median(new) <= median(b139) x (1 + NF)` |
| Python namespace, fastapi one worker (upgrades §5) | 693.3 M Ir / 1,586,312 environment calls and +154 M Ir in project_namespace | target control cost (0 environment Ir); record residual and beat CPU NF |
| Django instructions (row 39) | build 139's total | at build 139's or better |
| landing-gate lines (per-file walk points) | build 139 with InstrumentsOff | +0.2% instructions or less (brief.md section 3 item 6) |
| findings and parity | Ruff 12,770/13,167 overall; dagster 412/413 and 411/413 on dagster, Oxlint 2,644/2,687, Clippy 1,015/1,015, Tastemaker 294/294 | identical |

go, html, css, markdown, json and toml have no bar cell: their files run only in their provider benches, which must stay
no worse than build 139's at N and 4N.

The numbered reader opens separate fact and named layers over the frozen vocabulary, clearing both between files.
The visitor captures its fact dictionary for Python walked/structured fills. Execute translates file ids on binding.
Retain 41 optional capability mappings and the separate baseline answer. Test coverage before any file.
Read logical embedded text including WholeHost. Invalid coordinates refuse before filling. Complete walks use the
real writer for classify_written_fields and finished; the traversal helper accepts a generic recorder.
Keep DeclarationKind iteration and term numbers via strum::IntoEnumIterator and the language re-export.
Per-file project sinks are generic. Accumulate individually refused manifests beside readable rows in Ok(Resolved).
A project operation error propagates. Use the first file partial and its cause; retain independent project reports.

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

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `ryo_<lang>::linked` (all nine) | `I: ryo_language::Instruments`, passed to `link!`; inside, the language builds its `SyntaxPort` (held in `WalkPorts`, one `dyn` call per file) | edges/sdk, edges/cli, the lint images, the linter benchmarks, Tastemaker |
| `ryo_python::linked_with_settings` | `PythonParserSettings`, `I: ryo_language::Instruments` | the eight Ruff construction sites (moves.tsv) |
| python, inside `linked` | `ProjectContract::new(env)`: manifest readers, notes codec, module context; compose postcard once at link, lend it via the file view to Fillers::notes (also Go, Rust and TypeScript) | itself |
| rust, inside `linked` | `ProjectContract::new(env)`: its job scheduler on the caller's pool | itself |
| `fixtures::walk`, python `walk_with_settings` and `contracts::*`, rust `contracts::project`, typescript `contracts::*` | `I: ryo_language::Instruments` | tests and provider benches |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| the SDK, the linter, the query engine, any Ryo crate but `ryo_language` | not used |
| a store, dictionary or tree other than the ones `ryo_language` lends per file | through the walk request |
| a clock, allocator counter, tracing span or measuring adapter | `I` through `linked` |
| a global or static, but python's | python keeps build 139's two process-wide name tables of `annotation_evaluation` and two of `standard_library` (`OnceLock`, built once from the language's own constant lists) and the per-thread scratch of `annotation_evaluation` (`thread_local!`, its buffers kept between files), decision 7 |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
   | F11: route snapshot inputs | The provider verifies its own frozen routes. Each provider’s private recorder takes explicit roots, corpus name and reason and writes the snapshot. |
| F17: the cli's nine per-language cargo features | the `ryo` composition passes all nine `linked(..)` connections (edges/cli) |
| `ParseContract`, a second walk beside the walk | one walk, one project reader |
| `walk()` on the product surface | `fixtures::walk()` in the owning test target |
| python's `uses_project`: `true` in the parse copy, `false` in the walk | the walk answers `true` |
| Cargo features | provider tests and benches need no Cargo feature |

`PythonParserSettings` and `PythonTargetVersion` are data handed to the constructor, not switches.

| Measuring point | Where | Rows in / out |
|---|---|---|
| `<library>.walk.syntax` (`WalkSyntax`) | all nine, around the parse and tree write in the walk | out: elements written (python, typescript) |
| `<library>.walk.finished` (`WalkFinished`) | all nine, around `FileTreeWriter::finished` | no |
| `python.walk.model` (`WalkModel`) | python, around string annotations read as type expressions | in: strings examined |
| `typescript.walk.recognize` (`WalkRecognize`) | typescript, around the embedded script search | no |
| `<library>.walk.tree` (`WalkTree`) | rust (tape replayed into the tree), go (field roles classified) | out: elements written / classified |
| `python.project.manifest` (`ProjectManifest`) | python, around the manifest readers | out: manifests read |
| `python.project.context` (`ProjectContext`) | python, around the module context below the root | out: files consulted |
| `rust.project.spread` (`ProjectSpread`) | rust, around the project jobs spread on the caller's pool | in: jobs |

Each emitting library supplies its static point literal; shared operations use the language.* prefix.
Walk and project fixtures compare each provider point’s paired events and row totals with local expected counts.

Places with deliberately no point: each tree element written inside the syntax adapter (per element); one
`Fillers::<relation>` row (per row); recognising a path (per element); python, one file's note decoded (per element);
rust, one project job (per element). These are measured out of process by crate.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Move all nine onto the one contract, dropping `ParseContract`? | Yes: all nine move in the same landing as outbound/language | Accepted | go builds its walk twice and python's two copies disagree on `uses_project`; one contract, never two |
| 2 | Where do callers obtain the concrete walk? | The edge uses register. Provider cases compose the private walk in their own target. | Accepted | Owner D8 and U10 |
| 3 | Restore the allocation test and the per-language provider bench in all nine? | Yes, re-pointed at the walk as go's is, plus python's `fillers`/`manifest_reading` and typescript's `embedded`/`manifest_reading` workloads | Accepted | they held the contract, not the old reader; the language spec requires the allocation test |
| 4 | One dependency: how does a language reach the words it writes? | `ryo_language` re-exports them, so the nine import it alone | Accepted | five fewer edges to hold; the outbound/language listing has the re-export section (its 4b, decision 8) |
| 5 | Delete the 96 comment-only files during the move? | Yes: listed `left-behind` in moves.tsv with the reason | Accepted | they hold no code, two are misnamed as the home of measured gains; no hollow artifacts |
| 6 | Where `indent-region` and `mention` live | python declares `indent-region` and rust `mention` as named relations of the language (`named_declarations`, `Fillers::named`), read on build 139's named path; the catalog does not have them, and the other seven drop their absence arms | Accepted | owner (D2): "2. no fix it right now"; the leak rule (sheet 5L): "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; the cost is held by the Ruff suppression cell on dagster (`noqa-ranges`, perf row 56) and the Tastemaker rules that read `mention` (gate-outcome.md) |
| 7 | Python's process-wide tables and per-thread scratch | kept as build 139: `annotation_evaluation`'s two `OnceLock` name tables and `thread_local!` scratch, `standard_library`'s `COMMON` and `RELEASE` tables | Made | the code's way: built once from the language's constants, the scratch keeps a file after the first from allocating; moving them is a mechanism change no decision makes |
| 8 | The moved code's 141 lint silencers and the crate-level `dead_code` expectations | each fixed in the code by the per-lint rule of brief R3 (sheet 5x lists every site); fixture-only items `#[cfg(test)]`; `lib_test.rs` reaches the public items no unit test calls | Made | structure: the same answers and the same algorithms; every denied lint of BUILD.md section 7 is met in the code; the split hot functions are held by the G1 line of each crate |
| 9 | Python’s scalar render contract | one outcome per request, in order; the context text read once per request into python's own `RenderRole`; a rendered text interned into the lent words (`Rendered(TextId)`); `Unsupported(RenderReason::from(u8::from(UNRENDERED)))` | Made | structure over the scalar render in M2.89: the same text and the same reason (24) build 139 prints |
| 10 | Where do provider test helpers live? | Each provider has no Cargo features. Its probes compose its public factories with local doubles. Its tests own their doubles and expected data, and run outbound/language's shared contract checks (5.5). All nine test their own walk and project directly, including absence reasons in providers without manifests. | Accepted | Owner D8: "crates should be self contained" / "you can just mock the fixutr" |
| 11 | The allocation reference | Use the language read_tree traversal with its target-local discard writer through allocation_samples(I, dir). Three paired warmups precede two serial windows of twenty traversals of the same SourceFile. Compare walked <= parser in dhat blocks. Both use the sample path and bytes, file zero and unwanted notes and fields. | Made | Reading of f4ae3bd802 parse/service.rs baseline_in and parse/fixtures/samples.rs |
| 12 | Build Python’s parent-directory skip with the crate? | Skip only Absent parents per root; keep Unknown probes. | Accepted | D7: "i thought we were aligning on moving the speed upgrades in right off the bat"; upgrades §5. |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| I001 follow-up | benchmarks and owner | Use general whole fills. Target fastapi I001 minus F631 1,354 M to 413 M Ir, 587 byte-equal findings, I001 alone 0.455 s to 0.22 s. Named Python import relations lack approval. Record the cost left after the text rewrite before considering general join/regex changes. |
| Dotted-path memo across files | gate | FileProject::entry is per visit; no run-lived language state is agreed. Record the section 5.4 instruction remainder. |
| perf row 3's loss (fastapi +12%, dagster +16 to +27%) | ryo-fmx3.1.16.13 | I001 text belongs to benchmarks (upgrades §7); record remaining evaluation cost at the gate |
| whether `conformance`, `routes` and `numbered` pass at build 139 in each language; rust's open conformance item on token kinds | the build | verify actual provider fixtures during the build |
| python's `python.walk.syntax` holds the nested `language.consume`; self time by subtraction | the build | not tried |
| the six languages without a gate image | the build | measured only through their provider bench; no instruction count taken |
| `tm check` on the nine | the build | verify source placements and complete Tastemaker results at integration |
| the hot functions split for `too_many_lines` (python's field and schedule walkers, the schema tables; typescript's `held`, `project`; rust's `kind_of`) | the build | the G1 line of each crate holds the cost; not measured at drafting |
