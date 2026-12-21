# Language provider scaffold

This proposal covers the first render of `idiomatic.ryo/language`, `file-recognition`, `contract` and `benchmark`. In an isolated workspace with `idiomatic.ryo/language-crate` placed at `providers/{lang}`, run this command.

```sh
tm scaffold language-crate --at providers/grove --set library=willow --set relation=paths --set sample=sample.grove
```

Run the check inside a Cargo workspace that lists the generated provider as a member and supplies its inherited package metadata and lints. Without the Cargo workspace, TM cannot establish which Rust modules the crate reaches. Resolve the resulting orphan findings before interpreting fixture diagnostics.

On TM 0.1.7 this command writes 106 files. Selecting a new capture adds its manifest as file 107. The tree groups related modules and omits their declaration files. TM leaves the six evidence files listed below for the author to supply.

```text
providers/grove/
├── Cargo.toml
├── README.md
├── tastemaker.toml
├── benchmarks/provider/bench.rs
├── src/
│   ├── lib.rs
│   ├── lib_test.rs
│   ├── types.rs
│   ├── factory.rs
│   ├── tastemaker.toml
│   ├── cases.rs
│   ├── domain/
│   │   ├── extras/
│   │   ├── language/{constants,factory,service,service_test}.rs
│   │   ├── nodes/
│   │   ├── relations/collections/relations/
│   │   │   ├── fixtures/contract.rs
│   │   │   ├── paths.rs
│   │   │   └── paths/{factory,item,item_test}.rs
│   │   ├── syntax/{constants,factory,service,service_test,types}.rs
│   │   └── tokens/
│   ├── fixtures/relations/paths.rs
│   ├── inbound/use_cases/
│   │   ├── project/{factory,use_case,use_case_test}.rs
│   │   └── walk/
│   │       ├── {factory,use_case,use_case_test,readers}.rs
│   │       ├── readers/fills.rs
│   │       └── readers/fills/{factory,interface,service,service_test}.rs
│   └── outbound/syntax/
│       ├── adapters.rs
│       ├── adapters/willow.rs
│       ├── adapters/willow/
│       │   ├── factory.rs
│       │   ├── adapter.rs
│       │   └── adapter_test.rs
│       └── fixtures/
└── tests/
    ├── allocation.rs
    ├── conformance.rs
    ├── points.rs
    ├── numbered.rs
    ├── routes.rs
    ├── standard.md
    ├── support.rs
    ├── support/
    │   ├── {allocation,conformance,contract,numbered,points}.rs
    │   └── {relations,replay,routes,tables_fake}.rs
    └── fixtures/
        ├── corpus/
        ├── relations/paths/expected.rs
        ├── standard/
        └── suite/
```

Add `--set case=walk/input` to the same command to generate one additional file, `tests/fixtures/walk/input/case.toml`. The manifest is a draft. On a fresh provider, TM rejected its unfilled capture slots and missing expected outputs. Supply independently checked answers and run each selector through the replay audit.

The author supplies the allocation sample, the input for each relation and the four frozen results. For this example the missing paths are

```text
tests/
├── fixtures/
│   ├── allocation/sample.grove
│   └── relations/paths/input.grove
└── frozen/
    ├── rows.digests
    ├── adapter.digests
    ├── completeness.tsv
    └── metadata.tsv
```

The first render leaves Cargo dependency bindings to the author. It derives parser imports in the provider and source manifests from the selected library. Bind the interfaces, factories, traversal storage, provider vocabulary, parser behavior, schema conversion, independent fixture expectations and tests. Confirm the Rust import spelling when binding the Cargo package.

The path classifier receives its instruments through `domain::language::factory::new`. The walk delegates recognition to that classifier. The engine visitor retains its own request buffers. Fill in parser capabilities, reader scratch cleanup and project relation support. The benchmark chooses the symbol table in `link_provider`. Its registrar supplies that table to the numbered walk and opens one typed reader per workload before timing. Supply the independently expected relation set, generated source and recognized path.

The scaffold’s `pinned_inputs` loads `tests/fixtures/allocation` and sorts the samples by filename. When migrating a provider with a pinned list, load its original paths from `tests/fixtures/corpus`, `tests/fixtures/allocation` or both, in their published order. Keep the existing Divan workload name in `CORPUS_NAME` and list intentional empty inputs in `EMPTY_SAMPLES`. The benchmark checks for missing and unexpected empties, relation drift and refused fills.

Vocabulary declarations can stand alone. When a provider implements `src/domain/nodes/service.rs` or `src/domain/tokens/service.rs`, the same scaffold command writes the missing sibling `factory.rs`. Declare it in the existing module and fill the typed inputs to `new`. A custom domain concept owns its own factory through the concept spec.

## What the worker receives

The [recognition migration](https://github.com/idiomatic-sh/idiomatic/pull/869) uses one contract across all nine providers. A recognizer receives the worker’s instruments at construction. Only the path crosses its operation boundary.

```rust
// Shared walk interface
pub trait LanguageServicePort {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;
}

// In the walk implementation
fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
    self.ports.language.recognizes(path)
}
```

The project worker separately receives a classifier for manifest basenames. For example, Python accepts `.py`, `.pyi` and `.pyw` as native source. It treats a nested `pyproject.toml` as configuration and `pyproject.toml.py` as source. Replacing recognition leaves the manifest registry unchanged.

A provider may have extra syntax decisions. JSON still chooses the appropriate dialect. TypeScript also accepts embedded scripts. An injected native claim takes priority over embedded detection. Exercise a real visit when those policies can overlap, including a path with no embedded blocks.

The provider roots expose one factory. Selection of the remaining walk collaborators still needs to move to the edge. The direct recognizer and classifier tests do not establish that the final edge can replace every provider dependency.

## Discovering provider parts

The provider name, domain concepts and collection members are directory names. A directory declaration can contain only the module declarations for its roles. A part with an implementation and a test always has a directory. A flat file per instance is appropriate only for a role whose entire design consists of one file. Parser inputs and reference corpora preserve their original filenames.

```text
src/domain/relations/collections/relations/
├── fixtures.rs
├── fixtures/contract.rs
├── {relation}.rs
└── {relation}/
    ├── factory.rs
    ├── item.rs
    └── item_test.rs
```

The collection declares its shared test support with these two modules.

```rust
// src/domain/relations/collections/relations.rs
#[cfg(test)]
pub(crate) mod fixtures;

// src/domain/relations/collections/relations/fixtures.rs
pub(crate) mod contract;
```

The [fixture rule](../../../../tastemaker/rules/no-runtime-fixtures/0.2.1/rule.toml) checks the enclosing declaration, the fixtures module and the named child. A directory called `fixtures` alone grants no exemption. Removing the gate makes both files subject to production checks. In a fresh scaffold that exposes two fixture references. An adjacent production item that imports the same fixture fails independently. A production path override or `include!` in the checked sources can make the module’s ownership ambiguous. In that case the rule keeps checking for runtime references.

The item module exposes the constructor and hides implementation details.

```rust
pub(crate) mod factory;
mod item;
#[cfg(test)]
mod item_test;
```

The provider command writes the selected relation and registers it in both suites. The item factory takes the worker’s instruments and the dependencies that relation uses. The checker and the local cases exercise the same instance. This excerpt shows the `paths` test. The author supplies `dependencies` for that reader. Bind worker collaborators to `point.worker()` and any tree or dictionary storage to `point.storage()`. These are separate instances of the same recorder type.

```rust
use crate::fixtures::reading::BoundReader;

let point = ryo_replay::PointProbe::new(concat!(
    env!("CARGO_CRATE_NAME"),
    "::domain::relations::collections::relations::paths::item::",
    stringify!(PathsItem),
    ".fill"
));
let item = super::factory::new(point.worker(), dependencies);
let reader = BoundReader::new(item, point.storage());
check(&reader);
run(CASES, Word::Succeeds, |source| {
    Ok(point.verify_once(|| reader.reading(source)).expect("one worker fill"))
});
```

The factory exposes the capabilities of its reader. An ordinary reader returns `impl FillItem`. A reader with a declared key returns `impl KeyedFillItem` from the same `factory::new` so the worker can request keyed dispatch. The [keyed example](../../../../projects/ryo/crates/languages/interface/tests/ui/pass_fills_by_key.rs) selects one of three links by source. Both variants get their column order from the catalog declaration.

The keyed implementation lives on the same reader. Its key declarations are checked against the catalog at compile time. The [worker-owned example](../../../../projects/ryo/crates/languages/adapters/python/src/domain/relations/collections/relations/binding_shadow/item.rs) uses this form.

```rust
impl<I: Instruments> KeyedFillItem for BindingShadowItem<I> {
    ryo_language::fills! {
        method BindingShadowItem, self, kit = &self.instruments;
        keys(ryo_language::BindingShadow);
        key(Column::BindingShadow(BindingShadowColumn::Binding)) |file, words, key, rows| {
            file.keyed.binding_shadow_rows_of(file, words, key, rows);
        }
    }
}
```

The test table borrows independent, literal expectations. The observed `Reading` owns the decoded rows and every report of incomplete coverage. This example uses a five-cell row for the token link from file 1, position 0 to position 1 with link kind 7 and span 0..1.

```rust
Expect::Value(Reading {
    rows: std::borrow::Cow::Borrowed(&[[4_294_967_296, 4_294_967_297, 7, 1, 1]]),
    causes: std::borrow::Cow::Borrowed(&[]),
})
```

The source and integration modules both load `tests/fixtures/relations/paths/expected.rs`. The central runner calls `check_item_contracts` with the registered fixtures and the production row provider. A fixture can also describe a fact the engine computes. It needs an oracle, but its presence alone cannot require another provider implementation. The collection rule requires the sibling module as soon as the item exists.

For example, scaffolding the `paths` fixture creates the registration, the unit module and the one typed answer shared with integration tests.

```rust
// src/fixtures/relations.rs
mod paths;

// src/fixtures/relations/paths.rs
include!("../../../tests/fixtures/relations/paths/expected.rs");
```

The [registry rule](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/language/0.5.77/rules/external-oracles/rule.toml) rejects inline modules and redirects through `path` or `cfg_attr`. Keep the fixture folder as the key. Two fixtures can exercise one catalog relation. Rust's `extern_crate` input exercises `Defines` and has its own row set. During fixture updates, the bundle omits pinned rows. Unit cases still compile the typed answers and require valid source files.

The local proof exercises the collection contract and checks the member's expected rows. The production replay and its independent oracle remain separate obligations. An unknown sibling, a missing local proof and a constructor returning the concrete item fail separate checks.

### Provider inventory

The [provider inventory](https://github.com/idiomatic-sh/idiomatic/tree/762b06dbe/projects/ryo/crates/languages/adapters) counts Rust sources under `src/`, immediate directories under `src/domain/` and collection implementations at `collections/{collection}/{member}/item.rs`. The last column is the subset that implements catalog relations. Each provider has both walk and project use cases.

| Provider | Source files | Concepts | Collection items | Relation readers |
|---|---:|---:|---:|---:|
| css | 130 | 8 | 6 | 6 |
| go | 381 | 29 | 25 | 19 |
| html | 139 | 9 | 8 | 8 |
| json | 135 | 9 | 7 | 7 |
| markdown | 159 | 12 | 8 | 8 |
| python | 804 | 61 | 48 | 40 |
| rust | 495 | 37 | 27 | 21 |
| toml | 155 | 12 | 7 | 7 |
| typescript | 471 | 29 | 37 | 31 |
| **Total** | **2,869** | **206** | **173** | **147** |

The other 26 items are 23 manifest readers and three links. Rust resolves its 24 [declaration spellings](../../../../projects/ryo/crates/languages/adapters/rust/src/domain/refinements/service.rs) through a private exhaustive match and stores the three parameter spellings with their typed constants. They are data. The worker injects the [lookup service](../../../../projects/ryo/crates/languages/adapters/rust/src/domain/refinements/interface.rs) and measures it through the `refinements.name` replay. Every provider collection item requires the executable role, even in a directory named `refinements`.

All 147 relation members have a sibling test and a private implementation exposed through a factory. The [placement rule](../../../../projects/ryo/crates/languages/interface/tastemaker/rules/readers-in-items/0.3.0/rule.toml) checks direct trait implementations and fill macros. Each belongs in the relation collection, including source locations and token links. A walk helper may support that code without defining a second fill.

The integration check discovers each production item and compares its name with the fixture group in `tests/support/relations.rs`. Include its typed oracle in `item_fixtures()`. The catalog includes that group. Leaving an item only in the catalog fails both the static contract and the compiled suite.

### One layout for different languages

These four examples come from the nine-provider inventory above. Every provider implements both `WalkUseCase` and `ProjectUseCase`. The registered provider declares whether it needs project context. The project use case separately declares its manifest support and whether it supplies extra project entries. The engine can use those answers without branching on the language.

| Provider | Syntax adapter | Project context during walk | Project work | Collection items |
|---|---|---|---|---|
| [JSON](../../../../projects/ryo/crates/languages/adapters/json/src) | `jsonc_parser` | Ignores | No derived project state | 7 relations |
| [TOML](../../../../projects/ryo/crates/languages/adapters/toml/src) | `toml_parser` | Ignores | No derived project state | 7 relations |
| [Python](../../../../projects/ryo/crates/languages/adapters/python/src) | `ruff_python_parser` | Reads | Links modules and packages, contributes namespace entries | 40 relations and 8 manifest items |
| [Rust](../../../../projects/ryo/crates/languages/adapters/rust/src) | `ra_ap_syntax` | Ignores | Resolves Cargo workspaces, dependencies and file links separately | 21 relations, 3 manifest items, 3 links and 27 refinements |

JSON and TOML both expose mappings, entries, sequence elements, comments, string literals, source locations and syntax errors. TOML has additional internal concepts for documents and key slots. Python adds binding reads and resolution. Rust refines declarations such as methods, fields and traits. Each new reader follows the same layout. For example, the target relation directories include

```text
src/domain/relations/collections/relations/
├── entry/               JSON and TOML
├── binding_resolution/  Python
└── attribute_path/      Rust
```

Each directory has `factory.rs`, `item.rs` and `item_test.rs`. These names illustrate discovered instances across four crates. No provider must implement the union of their capabilities. Each provider chooses its actual concepts and implements the common contract for each one. The [inventory](#provider-inventory) records the current migration gaps.

### Comparing syntax rows

Each parser adapter implements `fixtures/oracle.rs`. Its [template](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/language/0.5.77/templates/language-outbound-syntax-adapters-library-fixtures-oracle/template.toml) requires the same function in the completed adapter. The provider can choose the independent reference and row representations.

```rust
pub(crate) fn oracle(text: &str, rows: &OracleRows) -> Vec<String> {
    let expected = independent_parse(text);
    differences(rows, &expected)
}
```

The [input check](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/language/0.5.77/rules/oracle-inputs/rule.toml) looks for two distinct unshadowed inputs in this function. It rejects discarding them together and simple unconditional empty results. Check a known match and a deliberately incorrect row through the real comparator. Only the latter demonstrates that the comparison can report a difference.

### Outbound ports and test ownership

Across nine providers, 26 outbound ports have 34 adapter implementations. Each implementation needs a local constructor. The shared syntax contract lives in the language interface. Each additional port declares its own interface. An adapter and its fake both run that port's shared cases.

The [port](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/provider-port/0.1.5/spec.toml) discovers each adapter module and checks its registry. The [implementation](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/provider-implementation/0.1.5/spec.toml) owns its factory, adapter and contract test. This applies equally to an archive, a manifest reader and an embedded parser. Choosing the port and its implementation generates the module, factory, adapter and test together. Rerunning leaves edits intact. The provider supplies its operation names, inputs, outputs and contract cases.

The [operation check](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/provider-implementation/0.1.5/rules/measured-operation/rule.toml) requires each active method of the owning outbound interface to measure its own work. A direct constant or field getter taking only the receiver may omit measurement. An implementation consisting entirely of getters still fails. A measurement in another method, an unused closure or a disabled block cannot cover an operation. The rule checks source structure. Use recorded production calls to establish execution and balanced timing.

The [layout rule](../../../../tastemaker/rules/port-layout/0.1.2/rule.toml) checks every implementation independently. Moving a factory up to the port or keeping only a sibling's constructor fails.


```text
src/outbound/{port}/
├── interface.rs
├── adapters.rs
├── adapters/{implementation}.rs
├── adapters/{implementation}/
│   ├── factory.rs
│   ├── adapter.rs
│   └── adapter_test.rs
├── fixtures.rs
└── fixtures/
    ├── contract.rs
    ├── fake.rs
    └── fake_test.rs
```

The seven providers with an explicit growth test also own `tests/growth.rs` and `tests/support/growth.rs`. A helper cannot introduce that target. A local `src/fixtures/relations/{relation}.rs` is a single-file role. It includes its own `tests/fixtures/relations/{relation}/expected.rs`. A matching filename in another provider cannot supply that proof.

Frozen results have four named roles in `tests/frozen/`. They are `rows.digests`, `adapter.digests`, `completeness.tsv` and `metadata.tsv`. Supply real evidence after scaffolding. An empty generated file cannot stand in for captured data.

## Public construction

The edge calls `factory::new` for both ordinary connections and typed registration. These declarations in `src/lib.rs` keep the implementations inside the provider.

```rust
pub mod factory;
pub(crate) mod inbound;
pub(crate) mod outbound;
mod domain;
mod types;

#[cfg(test)]
mod lib_test;
```

In `src/factory.rs`, bind the worker factory and project once. The edge supplies the instruments, worker dependencies, dictionaries and registrar. The registrar determines the result type. `Instruments` extends `Clone + Send + Sync + 'static` in `tools/perf/instrumentation/interface/src/interface.rs`. Cloning the kit preserves the caller’s instrumentation. The classifier retains only that kit, so it satisfies the walk’s thread and lifetime bounds. This proposed completion omits imports and uses the scaffold’s worker interfaces with the existing `ryo_language::link!` registration form.

```rust
pub fn new<I, D, R>(
    instruments: I,
    dependencies: D,
    dictionaries: impl Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
    R: LanguageRegistration<I>,
{
    let project_inputs = dependencies.project();
    let walk = build_walk(instruments.clone(), dependencies);
    let project = build_project(instruments.clone(), project_inputs);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
```

### Project construction in the providers

Every provider binds the caller’s classifier and observation context when it builds the project reader. For example, the [JSON provider](../../../../projects/ryo/crates/languages/adapters/json/src/factory.rs) supplies its instruments and typed inputs to the [project factory](../../../../projects/ryo/crates/languages/adapters/json/src/inbound/use_cases/project/factory.rs).

```rust
// src/inbound/use_cases/project.rs
pub(crate) mod factory;
mod use_case;

#[cfg(test)]
mod use_case_test;
```

```rust
// src/inbound/use_cases/project/factory.rs
pub(crate) fn new<I, F, C>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = (),
    PerFile = ryo_language::NoPerFileProject,
>
where
    I: ryo_language::Instruments,
    F: ryo_language::FilesServicePort + Send + Sync,
    C: ryo_language::ProjectContextServicePort + Send + Sync,
{
    super::use_case::ProjectUseCaseImpl::new(instruments, dependencies.files, dependencies.context)
}
```

```rust
// src/inbound/use_cases/project/use_case.rs
pub(super) struct ProjectUseCaseImpl<I, F, C> {
    instruments: I,
    files: F,
    context: C,
}

impl<I, F, C> ProjectUseCaseImpl<I, F, C> {
    pub(super) const fn new(instruments: I, files: F, context: C) -> Self {
        Self { instruments, files, context }
    }
}
```

The [implementation](../../../../projects/ryo/crates/languages/adapters/json/src/inbound/use_cases/project/use_case.rs) receives just the path in `primary_role`. It calls the bound classifier under its own recorder. The [SDK contract suite](../../../../projects/ryo/crates/edges/sdk/tests/contracts/main.rs) exercises caller-selected connections, checks registration order and rejects duplicate names.

Providers that read manifests bind additional collaborators at the same boundary. Their factory can expose a constraint such as `impl ProjectUseCase<Derived = Linked>` so the compiler can check the selected manifest readers against the provider’s model. The concrete use case stays private. The nine existing replays retain the historical `ProjectContract.primary_role` clock name so comparisons across the rename keep the same measurement.

The [project forwarding rule](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/language/0.5.77/rules/project-construction/rule.toml) rejects a discarded or substituted input. The Rust contract requires a borrowed receipt even when no requested relation needs resolution.

```rust
// Inside the project use case
fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
    self.context.receipt(observed)
}
```

The shared dispatcher calls the same method on unmatched requests without running manifest readers. The result owns its copy of the receipt. The host checks it against the original observations before delivering buffered rows. This check remains independent of the injected context.

### What registration runs today

The [shared language factory](../../../../projects/ryo/crates/languages/interface/src/factory.rs) binds one recorder. Calling `files()` consumes that binding to create a classifier. Calling `context()` on a second binding creates an observation policy. Either field can instead receive an external implementation. Each selected service gets its own recorder and the unselected constructor never runs.

Every provider exposes one public function, `factory::new`. All four inputs come from the edge. A configurable provider receives its settings through the same worker selection as its other inputs. This caller chooses Python 3.7. The worker and the registrar use the same trees and dictionaries.

```rust
use ryo_language::ProjectInputsServicePort as _;
use ryo_python::settings::{PythonTargetVersion, Settings};
use ryo_table::table::interface::TableServicePort as _;

let dictionaries = ryo_symbols::factory::new(kit.clone());
let table = ryo_table::factory::new(kit.clone(), ryo_table::row_lookup::types::IndexSpare::default());
let trees = ryo_tree::factory::new(kit.clone(), table.row_lookup());
let lookup = ryo_language::FileTrees::lookup(&trees).clone();
let words = dictionaries.clone();
let project = kit.clone();
let settings = Settings::new(PythonTargetVersion::Py37);
let selection = ryo_language::factory::new(ryo_language::WalkSelection {
    instruments: kit.clone(),
    project: move || ryo_language::ProjectDependencies {
        files: ryo_language::factory::new(project.clone()).files(),
        context: ryo_language::factory::new(project.clone()).context(),
    },
    worker: move |observer| ryo_language::TextRoles {
        dictionaries: words.clone(),
        lookup: lookup.clone(),
        cells: ryo_language::CellsService,
        source: (),
        diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
        relations: settings,
    },
}).registration();
let connection = ryo_python::factory::new(
    kit, selection, dictionaries,
    &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
)?;
```

A fixed grammar needs no settings file. For a configurable grammar, scaffold `provider-settings` and declare `pub mod settings;` in `src/lib.rs`. The [record rule](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/language/0.5.77/rules/provider-settings/rule.toml) requires a public `Settings` struct with typed fields and a derived default. The [input rule](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/language/0.5.77/rules/settings-input/rule.toml) checks the last type argument of the worker’s `TextRoles` return value in both `factory::new` and `build_walk`. A missing binding, another type in that slot or a fifth factory parameter fails TM. The caller chooses the settings value. Provider tests must prove the configured behavior.

```rust
// Both functions take dependencies: D and have these bounds.
D: ryo_language::WalkDependenciesServicePort<I>,
D::Worker: Fn(I) -> ryo_language::TextRoles<
    Words, Lookup, Cells, (), Diagnostics, crate::settings::Settings,
> + Send + Sync + 'static,
```

The caller chooses the symbol table through the registrar. A custom `LanguageRegistration` supplies its `Table` through `symbol_table(&self)`. The same provider factory accepts either registrar. The worker uses the selected table when the query requests token spellings.

Every call to `link!` now supplies `register: registrar`. The previous form without a registrar no longer compiles. For direct construction, call `NumberedWalk::try_from((workers, dictionaries, select_table, kit))?` to validate and freeze the vocabulary. The closure `select_table` calls `LanguageRegistration::<I>::symbol_table(&registrar)` only after validation. Use that registrar for the pending registration. The walk keeps the table selected at construction.

The [link macro](../../../../projects/ryo/crates/languages/interface/src/connection/service.rs) checks the fixed vocabulary first. A failure returns before the registrar can publish anything. On success it passes the checked walk and linked project to the caller’s pending registration type. The [registration contract](../../../../projects/ryo/crates/languages/interface/src/walk/concepts/numbered/interface.rs) lets the caller choose the result. Registration consumes the bound inputs once.

```rust
// The caller can select the ordinary registry, a typed inspector or a test double.
let pending = <R as ryo_language::LanguageRegistration<I>>::Pending::from((
    registrar, name, build, checked_walk, project,
));
let result = ryo_language::RegistrationServicePort::register(pending);
```

The ordinary policy creates a connection with the checked walk’s instruments. The SDK and registration replay use that policy. A typed inspector can read the concrete walk and project before conversion. The generated provider fixture calls the same provider factory and leaves the worker dependencies for the author to fill.

```rust
// src/fixtures/contracts.rs
pub(crate) fn linked() -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError> {
    let kit = QuietKit;
    let dependencies = compile_error!("TM: bind the worker dependencies to the test kit");
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit);
    let trees = ryo_language::testing::trees::factory::new(kit);
    crate::factory::new(kit, dependencies, dictionaries, &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees))
}
```

The [fixture rule](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/language/0.5.77/rules/fixture-registration/rule.toml) requires the returned connection to come from the provider factory. A different registrar is allowed. Dropping the factory result and returning a separate connection fails.

### Checked worker construction

All nine providers pass a worker factory into [registration](../../../../projects/ryo/crates/languages/interface/src/walk/concepts/numbered/service.rs). The factory captures the caller’s instruments and any parser settings. The project gets the caller’s classifier and context once. The following excerpt shows the current Python binding.

```rust
let project_inputs = dependencies.project();
let walk = build_walk(instruments.clone(), dependencies);
let project = build_project(instruments.clone(), project_inputs);
```

The first walk supplies metadata and never parses files. Each reader owns another walk and reuses it across files. The registration instance owns recognition for both routing and detected visits. A worker with different vocabulary or parser configuration fails with `WalkError::WorkerMismatch` before parsing. The generated benchmark receives the same checked `NumberedWalk` and calls `open_typed()` once before timing. This checks the worker, opens dictionary layers and allocates scratch before any samples.

### What a provider implements today

The [shared contract](../../../../projects/ryo/crates/languages/interface/src/walk/interface.rs) separates the provider that lives across files from an operation borrowing one output tree. A provider implements `WalkProviderServicePort` for its metadata and factory binding. It chooses the associated `UseCase` type once. Each of the nine [provider implementations](../../../../projects/ryo/crates/languages/adapters/json/src/inbound/use_cases/walk/use_case.rs) implements exactly this operation.

```rust
pub trait WalkUseCase {
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError>;
}
```

The [reader](../../../../projects/ryo/crates/languages/interface/src/walk/concepts/numbered/service.rs) owns the parser, dictionary layers and reusable scratch. The engine supplies the destination tree and downstream consumer for this visit. They can have shorter lifetimes than the worker. The [constructor](../../../../projects/ryo/crates/languages/interface/src/walk/factory.rs) borrows those resources for the file. Rust statically selects the provider’s implementation through `From`.

```rust
// TypedWalkReader owns the tree, parser scratch and registered lookup.
let writer = self.tree.writer(W::Worker::KIND_COUNT);
let mut lend = crate::connection::concepts::file_visit::factory::new(
    &self.walk.walk,
    &self.walk.vocabulary.fields,
    &mut state,
    consume,
    self.walk.trees.lookup(),
    &self.tokens,
    instruments,
);
let outcome = crate::walk::factory::new(walk, writer, &mut self.scratch, &mut lend)
    .walk(request);
```

The [scoped visitor](../../../../projects/ryo/crates/languages/interface/src/connection/concepts/parsed_file_visit/service.rs) implements the [same port](../../../../projects/ryo/crates/languages/interface/src/connection/concepts/parsed_file_visit/interface.rs) as a test observer. The provider hands back just the completed tree, original request and typed model. The [JSON implementation](../../../../projects/ryo/crates/languages/adapters/json/src/inbound/use_cases/walk/use_case.rs) and the generated walk use the same handoff.

```rust
// In the provider, while the file model is alive.
self.visit.visit(ParsedFile {
    tree: finished_tree,
    request,
    model: &mut file,
});
```

```rust
// Shared provider-facing contract
pub struct ParsedFile<'file, M> {
    pub tree: &'file FileColumns,
    pub request: WalkRequest<'file>,
    pub model: M,
}

pub trait ParsedVisitServicePort<W: Fillers> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file;
}
```

The short mutable borrow lets a provider reuse its storage after the callback. The visitor binds the model to its registered recorder and lends lazy fact access to the engine through `NumberedConsumer`. A [test visitor](../../../../projects/ryo/crates/languages/adapters/python/src/inbound/use_cases/walk/use_case_test.rs) that only needs the file ID reads `file.request.file` directly. The engine decides which relations to request. A [unit test](../../../../projects/ryo/crates/languages/interface/src/walk/service_test.rs) gives the reader and storage distinct recorders and checks that only the reader records the lazy fill. The model's internal fields still need separate review.

The [numbered consumer](../../../../projects/ryo/crates/languages/interface/src/connection/concepts/typed_reader/interface.rs) accepts a file from either a concrete provider or the registered reader. A concrete source can be borrowed for the lifetime of this file. A file already using the registry's source type passes through unchanged. Keep the callback and the borrow local to the visit. For example, the SDK hands the original file to its consumer.

```rust
reader.visit(visit, symbols, &mut |file, syms| {
    consume.consume(file, syms);
})
```

The typed reader clears its tree after a successful or failed visit. The erased reader keeps the file until the next read or an explicit `release_tree()`. Both readers retain their own parser scratch.

Implementors must accept both source forms. The lifetime and relaxed size bound are part of the public contract. The [provider benchmark scaffold](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/benchmark/0.2.27/templates/language-bench-provider/template.toml) shows the complete implementation.

The [visitor test](../../../../projects/ryo/crates/languages/interface/src/connection/concepts/parsed_file_visit/service_test.rs) checks the injected sink before and after delivery. It also checks the second delivery leaves the sink unchanged. Run the visitor independently from the Ryo workspace with the saved [operation and expected outputs](../../../../projects/ryo/crates/languages/interface/tests/fixtures/language/vscode/case.toml).

```sh
cargo run --locked -p idiomatic-sh-ryo-replay --bin ryo-replay -- audit --package idiomatic-sh-ryo-language --case language.numbered_visit
```

The `language.numbered_visit` point covers the complete callback. It includes spelling, on-demand notes and the nested `language.consume` call. The `language.walk` point encloses the provider and visitor. These times overlap. The four captures check the path notes, the ordered numbered elements, one successful delivery and the measured element count.

A successful walk must deliver **exactly one** model. Check both the result of `visit` and the consumer count. Counting consumer calls alone misses a second attempt because the reader forwards only the first model. When a provider returns success with zero or multiple visits, the [reader rejects the walk](../../../../projects/ryo/crates/languages/interface/src/walk/concepts/numbered/service_test.rs) with `WalkError::Unsupported`. An explicit provider error takes precedence.

A callback can run before the provider reports an error. The [scan regression](../../../../projects/ryo/crates/engine/src/file_lend/service_test.rs) seeds a prior result, rejects the failed file’s appended findings and processes the next file on the same worker. This rollback covers the per-file findings vector. Callers that publish external side effects during the callback must handle a later failure.

The operation drops before scratch resets on both success and failure. Adding a writer to the method is a [compile error](../../../../projects/ryo/crates/languages/interface/tests/ui/fail_walk_extra_dependency.rs). This protects the operation signature. The outer `TypedReader::visit` still accepts a tree, symbol arena and consumer. The engine still needs to bind these at its own boundary. The reader still selects the visitor factory directly and the visitor constructs its token-word service. Both choices need to move to the composition root. Each syntax adapter has its own factory. All nine providers use the shared parser contract. Each file gets a fresh reader with exclusive access to its writer and the worker’s parser buffers. HTML needs no retained parser state and uses `()` for scratch.

Go and Rust write directly to the bound tree. Rust refuses a second read on that writer. TypeScript binds a host-selected dialect to the current reader so a later file cannot inherit it through scratch. A native script takes its dialect from the path. Python additionally lends its parsed module to the visitor. Its reader publishes the tree once and closes the parser measurement when the reader drops. No syntax tree copy crosses that boundary.

The SDK selects the dictionary service in its composition root. Production providers accept that service through the language contract. Provider fixtures enable the language crate’s `testing` feature in development dependencies to bind the same service without a runtime dependency on the symbols crate.

For typed registration, supply the edge’s own `LanguageRegistration` implementation. It receives the validated `NumberedWalk` and project engine before conversion to a connection. The two calls below illustrate independent choices of inputs.

```rust
let dictionaries = ryo_symbols::factory::new(kit.clone());
let direct = ryo_grove::factory::new(
    kit, direct_dependencies, dictionaries, &mut OrdinaryRegistration(ryo_language::SymbolTableService, trees),
)?;

let registered = ryo_grove::factory::new(
    other_kit, registration_dependencies, supplied_dictionaries, &mut registrar,
)?;
```

## Target composition of the worker

The following scaffold describes the remaining constructor migration. The edge chooses the parser, recognizer, syntax service and fact reader. The provider calls `parts()` once per worker. The engine owns scheduling and selects the visitor separately. The proposed selection interfaces below still require implementation in the shared crate. In the scaffold, `WalkDependenciesServicePort::project(&self)` returns the caller’s project dependencies before the worker selector moves into `build_walk`. The current providers take `ProjectDependencies` directly.

```rust
// src/factory.rs
fn build_walk<I, D>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
{
    let selected = D::Bound::from((
        dependencies,
        (
            crate::outbound::syntax::adapters::willow::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            build_readers,
        ),
    ));
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

fn build_project<I, F, C>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
) -> impl ProjectUseCase
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync,
    C: ryo_language::ProjectContextServicePort + Send + Sync,
{
    crate::inbound::use_cases::project::factory::new(instruments, dependencies)
}
```

Each implementation owns its factory. There is no factory at the outbound or port level. In `src/outbound/syntax/adapters/willow.rs`, keep the concrete module private and expose the constructor only inside the crate.

```rust
mod adapter;
pub(crate) mod factory;
#[cfg(test)]
mod adapter_test;
```

The local constructor binds the recorder to the parser once. Each file borrows the current writer and the worker’s reusable parser scratch for a short-lived reader. Only the adapter module and its factory need the concrete parser type.

```rust
// src/outbound/syntax/adapters/willow/factory.rs
use crate::domain::syntax::types::ParserScratch;
use ryo_language::walk::interface::SyntaxOutboundPort;

pub(crate) fn new<I: ryo_language::Instruments>(
    instruments: I,
) -> impl SyntaxOutboundPort<I, Scratch = ParserScratch> {
    super::adapter::SyntaxWillowAdapter::new(instruments)
}

// src/outbound/syntax/adapters/willow/adapter.rs
pub(super) struct SyntaxWillowAdapter<I> {
    instruments: I,
}

impl<I> SyntaxWillowAdapter<I> {
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
```

Each domain service and use case also has one local constructor. The parent module declares `pub(crate) mod factory;` alongside a private `mod service;` or `mod use_case;`. These constructors receive direct dependencies.

```rust
// src/domain/language/factory.rs
pub(crate) fn new<I>(
    instruments: I,
) -> impl LanguageServicePort + Send + Sync + 'static
where
    I: Instruments,
{
    super::service::LanguageService::new(instruments)
}

// src/domain/syntax/factory.rs
pub(crate) fn new<I: Instruments, C: Cells>(instruments: I, cells: C) -> impl SyntaxServicePort {
    super::service::SyntaxService::new(instruments, cells)
}

// src/inbound/use_cases/walk/factory.rs
pub(crate) fn new<I, S, L, V>(
    instruments: I,
    parts: (S, L, V),
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
    S: ryo_language::walk::interface::SyntaxOutboundPort<I> + 'static,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    V: super::readers::fills::interface::FillsServicePort<I>,
{
    let (parser, language, fills) = parts;
    let ports = super::use_case::WalkPorts { syntax: parser, instruments, language, fills };
    super::use_case::WalkProviderService::new(ports)
}
```

The shared `ryo_language::walk::interface::SyntaxServicePort` supplies the ordered vocabulary, encodes node IDs and reads kind names and borrowed token bytes. Pass borrowed `FileColumns` and the original source for a file. The encoder and instruments stay bound to the worker.

The provider offers the parser, language, syntax and fills constructors and the private `build_readers` function to the caller. Add each additional domain collaborator as a distinct `crate::domain::<concept>::factory::new` path. For an additional outbound role, pass its local `crate::outbound::<port>::adapters::<adapter>::factory::new` once in the same tuple. When a port serves several formats, give it one slot containing a tuple of distinct adapters for that port. Never pass an already constructed service, a second parser or a callback in its place. Three objects reach the walk. The syntax service is a dependency of the readers that need it. Construct it once and give those readers to the fills factory. The typed tuple is private to the construction step.

```rust
// Inside the caller's proposed bound selector.
fn parts(&self) -> (Self::Parser, Self::Language, Self::Fills) {
    let kit = self.kit.clone();
    let parser = (self.builders.parser())(kit.clone());
    let language = (self.builders.language())(kit.clone());
    let syntax = (self.builders.syntax())(kit.clone(), self.cells.create());
    let readers = self.readers.create(kit.clone(), syntax);
    let fills = (self.builders.fills())(kit, readers);
    (parser, language, fills)
}
```

The shared crate provides [`WalkFactoryServicePort`](../../../../projects/ryo/crates/languages/interface/src/walk/interface.rs). The selector in this example remains a proposal. A provider's private readers depend on its file view. A replacement parser must support that view or be paired with compatible readers.

## Fill dispatch

**The engine decides what to read and when. The provider knows how to produce the requested facts.** The composition root injects the provider reader into the engine visitor once. The language provider depends only on the shared visitor contract.

| Owner | Responsibility |
|---|---|
| Ryo engine | Screen files, choose relations and columns, reuse cached answers, allocate result storage and schedule reads. Own the visitor and its reusable request buffers. |
| Shared language interface | Define the request, borrowed file view, result, completeness and failure contracts. |
| Language provider | Parse its format, recognize its constructs and implement its fact readers. Keep parser and semantic state private. Build a language-specific index only when a requested fact needs it. |

For a syntax-only query the engine never asks for bindings. For a binding query the engine asks for the surviving relation and columns. Python can then build its [typed index](../../../../projects/ryo/crates/languages/adapters/python/src/inbound/use_cases/walk/use_case.rs) once for the file. Rust can defer [element hydration](../../../../projects/ryo/crates/languages/adapters/rust/src/inbound/use_cases/walk/use_case.rs). Neither provider decides which rules survive. The current [screening pass](../../../../projects/ryo/crates/engine/src/scan/concepts/screening_pass/service.rs) and [fact access](../../../../projects/ryo/crates/engine/src/scan/concepts/fact_access/service.rs) show where those engine responsibilities live.

### Migration from static relation calls

The [shared catalog contract](../../../../projects/ryo/crates/languages/interface/src/connection/interface.rs) now calls each relation on the worker that opened the file. The worker and its recorder stay in the [fact source](../../../../projects/ryo/crates/languages/interface/src/connection/service.rs). Only the model and per-request values cross the operation boundary. The visitor cannot supply a second recorder.

```rust
// The visitor already owns a borrow of the selected worker.
let mut facts = crate::connection::factory::new(self.provider, model);
let answer = facts.fill(relation, demand, words, out);

// Inside the worker's catalog method, a reader retained at construction streams rows.
self.ports.fills.assigns(&mut file.file, words, demand, rows);
```

The [Go worker](../../../../projects/ryo/crates/languages/adapters/go/src/inbound/use_cases/walk/use_case.rs) uses this path for all 19 relations. The [Python worker](../../../../projects/ryo/crates/languages/adapters/python/src/inbound/use_cases/walk/use_case.rs) binds 40 typed readers. Direct and provider walks share them. The direct walk reports the eight port-backed relations as absent. The [Rust worker](../../../../projects/ryo/crates/languages/adapters/rust/src/inbound/use_cases/walk/use_case.rs) holds 21 relation readers. All nine providers now use the same instance contract. The reader owns its collaborators. The shared dispatch returns `Asked` for a whole request or a matched key and `Whole` when it must scan the relation for an unsupported key. All 147 relation collection members have a factory and a private implementation. The [member proofs](https://github.com/idiomatic-sh/idiomatic/tree/9b860d73e/projects/ryo/crates/languages/adapters) exercise all 147 through the worker. The tests compare decoded rows, preserving duplicates under the conformance suite’s normalization. They do not establish row emission order. Changing one expected file cell per reader caused all 147 tests to fail at the row comparison.

The [member rule](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/relation-member/0.1.10/rules/measured-reader/rule.toml) checks that each local test takes both recorders from one probe and checks the result of a measured call. Every provider runs `verify_once` in its compiled tests. For each input, the probe requires one complete span for the named whole fill on the worker and zero spans for that name on storage. Other storage operations may run. Separating the recorders catches incorrect wiring even if the rows are right.

All 147 readers across nine providers passed the worker check. Swapping the recorders in a disposable checkout made all 147 fail. The [Python fixture](../../../../projects/ryo/crates/languages/adapters/python/src/fixtures/contracts.rs) uses the same provider factory for quiet and measured tests. The fixture chooses ordinary registration. Keyed fills and end-to-end heap attribution need separate evidence. Rust hydration and notes still carry collaborators in file data.

When a reader implements `KeyedFillItem`, its success cases also call the shared keyed checker. Keep both checks in the same subject, with the same worker, storage and probe. For example, the [token-link test](../../../../projects/ryo/crates/languages/adapters/python/src/domain/relations/collections/relations/token_link/item_test.rs) checks both directions.

```rust
let reader = probe(point.worker(), point.storage());
check_keys::<TokenLink>(&source, |path, text, key, position| {
    let slot = ryo_replay::KeySlot::new(position.ordinal, position.count)
        .expect("catalog key slot");
    point
        .verify_keyed_once(slot, || reader.keyed::<TokenLink>(path, text, key))
        .expect("one worker keyed fill")
});
check(source, |path, text| {
    point
        .verify_once(|| reader.reading::<TokenLink>(path, text))
        .expect("one worker fill")
})
```

TM looks for an inline callback and a checked operation on the same probe. The [compiled checker](../../../../projects/ryo/crates/languages/adapters/python/src/domain/relations/collections/relations/fixtures/contract.rs) takes the column order from the catalog and the hits from the fixture. The reader reports its own column count and ordinal. For each file and column, request every distinct pinned key and a valid miss. Require the exact answer including partial evidence. Keep duplicate rows. Compare classes across the complete set of hits so a split class cannot pass by comparing one row at a time.

The probe rejects a whole fill during a keyed call, a keyed span on storage, and missing or incorrect counters. The [dispatch tests](../../../../projects/ryo/crates/languages/interface/src/connection/service_test.rs) separately check legitimate fallback for unsupported keys. Keep each keyed replay selectable independently of these unit cases.

### Required walk reader layout

The walk requires `readers.rs`, `readers/fills.rs` and four files under `readers/fills/` named `factory.rs`, `interface.rs`, `service.rs` and `service_test.rs`. TM uses the assigned walk contract even when its factory is missing. Removing the factory and all six reader files from a fresh scaffold produced all six reader count failures. Removing the entire walk triggered the parent language spec. The project use case does not acquire a fills service.

### Worker dispatch contract

The walk implements [`Fillers`](../../../../projects/ryo/crates/languages/interface/src/connection/interface.rs). Its reader service stores the kit and the set of typed readers selected at construction. `FillDispatch` and `KeyedFillDispatch` are the existing operations on individual reader items. The worker prepares a view only when the engine requests it.

```rust
// src/inbound/use_cases/walk/readers/fills/factory.rs
//! Bind the worker's recorder and its typed relation readers.

use super::interface::{FillsServicePort, RelationReadersServicePort};

/// Construct a single dispatcher for the lifetime of this worker.
pub(crate) fn new<I, R>(instruments: I, readers: R) -> impl FillsServicePort<I>
where
    I: ryo_language::Instruments,
    R: RelationReadersServicePort<I>,
{
    super::service::FillsService::new(instruments, readers)
}
```

The [interface template](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/contract/0.8.32/templates/fills-interface/template.toml) declares the supported relations once. The following example expands the comment operation for a provider that reads comments. The caller supplies the current file view, dictionary, demand and row sink. The service owns recorder and reader selection.

```rust
// Inside the implementation of FillsServicePort<I>.
fn comment(
    &self,
    file: &mut RelationFile<'_, I>,
    words: &mut Dictionary<I>,
    demand: &Demand,
    rows: &mut impl Rows<<ryo_language::Comment as RelationsItem>::Row>,
) -> Fill {
    let start = self.instruments.enter(PointName::from(concat!(module_path!(), "::comment")));
    let answer = self.readers.comment().filled(file, words, demand, rows);
    self.instruments.leave(start, &[]);
    answer
}
```

A keyed reader uses `filled_keyed` to preserve indexed lookup and fallback. Return the reader's evidence unchanged. Stream rows directly to the existing sink. Keep needed scratch and temporary file views inside the visit. Avoid building a second parser, a second reader graph or an intermediate table.

Across the nine providers, the service tests expand each worker’s own reader list and require every registered relation to report `Coverage::Answers`. This checks all 147 typed readers. It does not cover additional relations supplied by the engine or by separate port-backed operations. The linked tests distinguish those cases separately.

The [service test](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/contract/0.8.32/templates/fills-test/template.toml) checks the same coverage table against the service and the linked worker. The cases distinguish a supported relation, one delegated to another subsystem and an absent relation with an exact cause. A measured comment read checks every pinned row and requires a single dispatch on the worker's recorder and none on storage. The replay must attribute the measured call to the source that implements it.

## Additional services and readers

A vocabulary with operations follows the same pattern as syntax. Plain vocabulary data remains in `types.rs`. A walk helper can own parser-specific behavior. Catalog fills always belong to their relation items. If that reader has a service, its factory sits beside the private `service.rs`. The following examples use proposed vocabulary and format contracts. Each code fragment belongs to the file named above it.

```rust
// src/domain/nodes.rs
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

// src/domain/nodes/factory.rs
pub(crate) fn new<I: Instruments>(kit: I) -> impl super::interface::NodesServicePort {
    super::service::NodesService::new(kit)
}

// src/inbound/use_cases/walk/readers/format.rs
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

// src/inbound/use_cases/walk/readers/format/factory.rs
use crate::domain::nodes::interface::NodesServicePort;

pub(crate) fn new<N: NodesServicePort>(nodes: N) -> impl super::interface::FormatServicePort {
    super::service::FormatService::new(nodes)
}
```

The caller selects the reader when constructing the fill dispatcher. A component constructor receives only the collaborators it uses. Keep the reader implementation private.

## Syntax adapter

The [shared contract](../../../../projects/ryo/crates/languages/interface/src/walk/interface.rs) separates the worker’s parser from the reader for a particular file. The adapter names its scratch and reader types. JSON keeps its decoding offsets and open nodes in parser scratch. The walk owns the rest of the file state.

```rust
pub trait SyntaxOutboundPort<I: Instruments>: Sized + Send + Sync + 'static {
    type Scratch: Default + 'static;
    type Reader<'a, Tree: TreeReadServicePort>: SyntaxReadServicePort
        + From<(
            &'a Self,
            &'a mut Tree,
            &'a mut Self::Scratch,
        )>;
}

pub trait SyntaxReadServicePort {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError>;
}
```

In the [JSON walk](../../../../projects/ryo/crates/languages/adapters/json/src/inbound/use_cases/walk/use_case.rs), bind the reader before parsing. Close the measurement even on failure. Release the writer before the visitor borrows the finished tree.

```rust
let result = S::Reader::from((&provider.ports.syntax, &mut *tree, &mut scratch.parser))
    .read(&request);
provider.ports.instruments.leave(start, &[]);
result?;
```

The adapter receives the whole request because the path can select a dialect and field demand affects the tree. A fatal parse error ends the walk before the visitor runs. Recoverable diagnostics stay on the file. The engine decides which relations to request. Record substitutions through instruments injected into the test doubles.

The current shared reader ends the operation and calls `scratch.reset_after_file()` after each attempted parse. The engine must also release its pending requests and index before the next file. Exercise successful reuse after failures as well as consecutive successful visits.

### File-view lifetime

The [CSS walk](../../../../projects/ryo/crates/languages/adapters/css/src/inbound/use_cases/walk/use_case.rs) uses two consecutive borrows. The syntax reader releases the writer and parser buffers before the view reader borrows the completed state. The edge chooses the view worker through its [factory](../../../../projects/ryo/crates/languages/adapters/css/src/domain/file_view/factory.rs). The same service type has two states. The worker owns the collaborators selected at construction. Its file reader borrows the worker’s instruments and the file buffers. Only the borrowed state implements the operation that opens a file.

```rust
S::Reader::from((&provider.ports.syntax, &mut *tree, &mut scratch.parser))
    .read(&request)?;
let file = F::Reader::from((&provider.ports.views, scratch))
    .open(ryo_language::finished(tree), &request);
```

The [view contract](../../../../projects/ryo/crates/languages/adapters/css/src/domain/file_view/interface.rs) gives the worker and the file separate lifetimes. The result may retain the file buffers after the reader is consumed. The walk owner calls `reset_after_file` after a walk. Opening a view does not reset the parser’s output. Keep the request free of dependencies. Preserve the existing measurement at the operation and test that opening the next file at the same span cannot read the previous file’s decoded text.

## Kind codes and measured vocabulary

Every provider declares the ordered variant families and the unknown value next to its kind enum.
The shared macro generates the pure conversions and iterator. Keep handwritten operations in the
service. The service collects the ordered names under the worker's instruments. Its module path
owns the existing measurement point.

```rust
// src/domain/syntax/types.rs
ryo_language::kinds!(@codes pub(super) Kind {
    Node(Node), Token(Token), Extra(Extra)
} unknown Kind::Extra(Extra::Error));

// src/domain/syntax/service.rs
use super::types::{kind_name, kinds};
ryo_language::kinds!(@names pub(super));
```

Use the provider's actual variants and fallback. A sibling that consumes the conversion may
require crate visibility. The [placement rule](../../../../projects/ryo/crates/languages/interface/tastemaker/specs/language/0.5.77/rules/provider-syntax-kinds/rule.toml)
checks both declarations. The vocabulary replay checks the exact ordered names and one call
to the service point.

## Shared syntax behavior

Both generated tests run local cases and call the same checker in `src/outbound/syntax/fixtures/contract.rs`. The checker opens a tree and binds its writer for each case. The adapter test uses the component factory and the fake test supplies its own scripted implementation.

```rust
// adapters/willow/adapter_test.rs
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    check(&super::factory::new(QuietKit));
}
```

```rust
// fixtures/fake_test.rs
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    check(&SyntaxFake::new(QuietKit));
}
```

The shared cases cover valid and incomplete text. State the expected tree, spans and recovery diagnostics independently of the parser. Apply the same expectations to both parsers. Once all comparisons pass, the checker records the concrete subject. TM requires both calls and CI checks the passing test, checker and subject.

## Replay dispatch

The provider declares the same Cargo selection for every language. Bind the replay runner in the package's development dependencies when filling the scaffold.

```toml
[package.metadata.ryo.performance.component-replay]
kind = "test"
name = "conformance"
```

The conformance executable handles test discovery, passes selected operations to `support::run("replay", …)` and runs ordinary conformance otherwise. The selected branch returns the verdict immediately. The support arm converts the error while preserving success or failure.

```rust
// tests/conformance.rs, inside main
if ryo_replay::selected_from_args(std::env::args_os().skip(1)) {
    return support::run("replay", support::ManifestDir(env!("CARGO_MANIFEST_DIR")));
}

// tests/support.rs, inside the match on check
"replay" => replay::run(root.0).map_err(|error| error.to_string()),
```

The replay arm returns the verdict from `tests/support/replay.rs`. For example, a provider with a captured path classification can register it as follows.

```rust
use ryo_replay::{ReplayError, Suite};

pub(super) fn run(manifest_dir: &str) -> Result<(), ReplayError> {
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<ryo_replay::rows::CapturedPath<ProjectRole>>(
        std::path::Path::new(manifest_dir).join("tests/fixtures/paths/case.toml"),
    )?;
    suite.finish()
}
```

Supply the provider's `ProjectRole` binding and captured input with an independent classification. Register each additional operation before returning the suite result. TM checks the route and registration structure. The replay tools verify dispatch, the recorded operation and rejection of a wrong expected value. For CSS, run both checks from the repository root.

```sh
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- check --package idiomatic-sh-ryo-css --case project.primary_role
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- audit --package idiomatic-sh-ryo-css --case project.primary_role
```

## Constructor checks

The TM scenarios reject a missing or bypassed worker builder, substituted dependencies, and a replaced dictionary or registrar. The shared constructor check recognizes direct named arguments to a qualified macro returned from a factory. The provider check verifies the particular registration macro. Neither check proves what expanded code does.

An earlier Rust 2024 exercise used stand-ins for the proposed syntax and visitor interfaces. It ran the same seven requests against an owned model and a borrowed model. Each made seven parse attempts, six visits, eight reads, five lazy index builds and seven resets of each owner. Cases covered a skipped read, two demands on one index, parse failure, reader failure, visitor failure and successful reuse. Removing either reset broke reuse. Rust rejected keeping borrowed index entries beyond the visit. These are isolated checks using stand-ins. They do not establish production replay coverage, memory use or speed.

An earlier isolated Rust 2024 proof compiled a shared contract, a provider and an external caller. It used generated parser, language, syntax, walk and project constructors. The baseline invoked all four provider factories and each replacement skipped the corresponding factory. The caller registered a baseline and swapped the parser, recognition service, syntax reader and fill dispatcher one at a time. Each binding ran three visits across two workers with exact trace assertions. A direct import of the private inbound factory failed with E0603. The walk constructor eliminated the four dependency-parameter findings on the earlier selector method. The original registration method had three more dependency findings. Moving those inputs to the shared constructor reduced the isolated interface check to zero and reproduced all five traces byte for byte. The experiment used stand-in contracts and simplified operations. It did not run the production registration macro, real parsers or allocation checks.

## Migrating existing language providers

`Keys::intern_key` now returns `InternedKey`. A failed reservation has no valid representative. On `InternedKey::Refused` or `KeyWordPush::IndexPartial`, withhold all classes from the file, report the incomplete relation, and call `clear_keys` before reusing the index.

Implement `ProjectUseCase::entry_source` in place of the old `ProjectUseCase::project_entries`. Return `ProjectEntrySource::Absent` when the provider needs no extra observations. Otherwise return `ProjectEntrySource::Provider(self, writer)`. The writer appends paths without disturbing earlier providers' entries. The linked engine supplies its instrument kit and counts the appended paths before sorting and deduplication. Callers of `ProjectEngine::project_entries` keep the same interface.
