# contract 0.8.0

The contract part's body is `use_case.rs` and its test `use_case_test.rs` (was `contract.rs`, `contract_test.rs`), and its `trait` param names the use-case traits of the language contract crate by their full paths, `ryo_language::inbound::use_cases::walk::interface::WalkUseCase` and `ryo_language::inbound::use_cases::project::interface::ProjectUseCase` (was `ryo::languages::Parse`, `ryo::languages::Project`); `contract-implements` reads the import of that path and `impl <last segment> for`. The parse part is the walk part (`WalkContract`); `semantics-in-parse` reads the walk's directory. Every scenario is 0.7.1's with these paths and names. Bead ryo-fmx3.1.13.23.4.138 (tm-entries.md section 4).

# contract

## 0.7.1

The merge of 0.7.0 and 0.6.1, which were made apart (the fused integration and checkpoint 350): the `semantics` template answers the four control-flow relations of 0.7.0 and the `attribute-path` relation and `SemanticAnswers` of 0.6.1, and the project contract takes `languages::ProjectEntries`. Each change is as its version below describes.

## 0.7.0

The `semantics` template renders the four relations the catalog adds as `optional`: `flow_edge`, `flow_block`, `flow_member` and `flow_step`, the control-flow facts of a language's read, each answered `NotYetRead` until the language reads it. The scenario `impl-missing` expects one finding more for each. Everything else is as in 0.6.0.
## 0.6.1

`Parse` renders `semantics` answering `languages::SemanticAnswers::Absent`, in place of `None` from an `Option<&dyn languages::Semantics>`: the engine's `ParseUseCase::semantics` answers the nominal `SemanticAnswers` (`Supplied` with the language's `Semantics`, or `Absent`). The `semantics` template's `why` names `languages::SemanticAnswers::Supplied(self)`, which a language with a `semantics.rs` answers. `Project` renders `project_entries` taking `&mut languages::ProjectEntries`, the engine's buffer since the port changed, in place of `&mut Vec<languages::FilePath>`. The rendered fixtures and the scenarios carry both, so a scaffolded contract compiles against the ports as they are. Everything else is as in 0.6.0. 0.6.0 is removed with this version, not kept as published: nothing has been released, and an unreleased version keeps no copy for compatibility.

## 0.6.0

A contract part may hold `semantics.rs` (`count = { min = 0 }`), rendered by the new template `semantics`: the parse contract's struct implementing `ryo::languages::Semantics`, one method for each relation the catalog declares `optional`, each answered `NotYetRead` until the language reads it. `Parse::semantics` answers `Some(self)` when the file is there and `None` when it is not. The template renders only for the `ryo::languages::Parse` contract and refuses the file under any other. The new rule `semantics-in-parse` finds an `impl Semantics` in any file of the part but the parse contract's `semantics.rs` (scenarios `semantics-in-parse-semantics`, `semantics-in-contract`, `semantics-under-project`), so `contract.rs` keeps the baseline list and `semantics.rs` the optional one. Everything else is as in 0.5.0.

Edited in place: the `semantics` template answers the catalog's new optional relation `attribute-path` (`fn attribute_path`), `NotYetRead` like the rest, so a contract rendered from it implements every method of `ryo::languages::Semantics`.

## 0.5.0

`Parse` no longer renders the methods of the relations the catalog declares `optional` (`identifier`, `binding_read`, `token_link` and the rest): the engine's `ParseUseCase` no longer has them, and a language that answers them does so in its `Semantics`. The scenario `compiler-feature-method-is-required` goes with them: what it proved, that an optional relation cannot go unanswered, is now the compiler's refusal of a `Semantics` without the method. The rendered fixtures carry the change, and the scenarios that mutate a rendering expect one finding fewer for each removed member. Everything else is as in 0.4.0.

## 0.4.0

`Parse` renders the required `ParseUseCase` method `semantics`, answering `None`: a language that implements no `Semantics` says so once, and a scaffolded contract compiles against the engine's trait as it is. The rendered fixtures carry it, and the scenarios that mutate a rendering expect one more finding for each member it lacks. Everything else is as in 0.3.0.

## 0.3.0

A scaffolded contract compiles against the engine's traits as they are. `Parse` renders the explicit `ParseUseCase` methods `begin_semantics` (the buffer-filling `SemanticSlot` the language leaves empty), `completion_requirement` (`Independent`), `extend_file_model` and `recognizes_explicit` (`Declines`), and answers the relations `standard_library_import` and `token_link` as `NotYetRead`. `Project` renders `project_entries` (which fills the engine's buffer), takes the `observed_entries` of its request into `Resolved`, iterates `manifests()` by copy and answers `project_namespace_membership` as `NotYetRead`. The rendered fixtures carry them, and the scenarios that mutate a rendering expect one more finding for each member it lacks. A throwaway language scaffolded from `language` 0.4.0 compiles with `cargo check --all-targets`.

Edited in place: places `no-runtime-fixtures@0.2.0`, where it named its earlier version, so a product that places it locks one version of the rule: two versions of one rule share its id, and the earlier entries ran the later query.

Edited in place: the module file of a directory is `<dir>.rs` beside it, never `<dir>/mod.rs` (owner, 2026-11-11; `mod_module_files` denied by cargo-workspace 0.13.0): a group of the part's own cases is `fixtures/<group>.rs`.

Edited in place: the `contract-fixture` template's scenario places `fixtures/links.rs`, the form the spec places.

Edited in place: places `unit-cases@0.2.0`, which reads a namespace `*_test.rs` with the tables of its groups.

Edited in place: the `unit-cases` entry reads `*_test/**/*.rs` beside its own files, the flat groups and the group directories of a namespace test, which the rule reads only when its entry includes them.

## 0.2.0

A contract part may hold readers: `readers.rs` (the list of concepts), `readers/<concept>.rs`, and for each concept `composition.rs` (the readers bound to the grammar adapters that serve them, the one place that may name an adapter), `service.rs`, `types.rs`, `constants.rs`, the proof `composition_test.rs` (and its groups) or `service_test.rs`, and `fixtures.rs` with `fixtures/<file>.rs`. The part may also hold `constants.rs` and `service.rs` of its own. All are optional (`count = { min = 0 }`), so a contract without readers is unchanged. New templates `reader-list`, `reader-module`, `reader-composition`, `reader-fixtures`, `reader-fixture`. Fixtures: `contract-with-readers`, `reader-composition-without-its-role`.

Also `fixtures.rs` and `fixtures/<group>/mod.rs` of the part itself, optional, for a proof grouped by concern: templates `contract-fixtures`, `contract-fixture`.

## 0.1.0

The first version: a language's `parse` and `project` are contract parts, not use cases. A contract part is `contract.rs`, which imports the engine's trait (`ryo::languages::Parse`) and implements it for the struct `<Part>Contract`, and `contract_test.rs`, the language's own cases in the one test shape. The `trait` param names the trait, and the rule `contract-implements` holds that the file imports that exact path and implements it. The language spec places the two contracts and their module files; the part has no interface, types, errors or fakes of its own. Fixtures: the complete contract, no test, no contract file and a contract that does not implement its trait, the four of the rule and the templates' own.

The `contract` template's struct names no visibility: a contract may be `pub` or `pub(crate)` (a template that names a visibility is compared exactly). Fixture `crate-visible`.

The `contract-test` template renders no runner: like every test template, it holds the `CASES` table and the subject, and the author writes a `run(CASES, Word::<word>, subject)` runner exactly for each case word the table has rows of. `test-runners-match-rows` is placed beside `test-shape` and `case-expectation`. The fixtures' tests keep only the runners of the words they have rows of; new fixture `test-with-rejects-row-without-runner`.

**Per-file methods fill the engine's buffers.** New rule `contract-fills-buffers` (contract.rs): a method of the trait impl that takes a parameter beside `self` returns no `Vec`, `String`, `Box`, map or `Self::<Assoc>` by value; the engine owns the per-file buffers and the language fills them. Fixtures: `fills-a-buffer`, `methods-without-a-file`, `derived-state-in-a-result` (pass), `returns-a-vec`, `returns-a-string`, `returns-a-result-of-a-box`, `returns-an-associated-type` (violation). Edited in place: the package is frozen.

**A scaffolded contract compiles and answers honestly.** The `contract` template renders the whole implementation for each engine trait: `Parse` holds the syntax port, recognizes no file, builds no tree and has no kind, reads `syntax_tree` through its item and answers every other relation `NotInThisLanguage` (`NoSuchConstruct`); `Project` names no manifest and answers every manifest relation `NotInThisLanguage` (`NoManifests`). The struct is `pub(crate)`, and `ParseContract::new` takes the port. The `contract-test` template renders cases that pass: the engine's refusals (and, for `Parse`, a file the language does not recognize, refused as unsupported; for `Project`, a repository with no manifest) with their runners, with no `todo!`. Fixtures: `example-project` of both templates, `public-struct`, `without-subject`; the others regenerated from the rendering. `crate-visible` is gone: the template names `pub(crate)`.

**The scaffolded contract answers `call_argument` and `resolves`**: the `contract` template renders the two `Parse` methods the engine added, each absent with `NotYetRead` like every other relation the scaffold does not read; the rendered fixtures carry them. Edited in place.
