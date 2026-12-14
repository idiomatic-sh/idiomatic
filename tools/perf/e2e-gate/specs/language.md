# Language provider scaffold

This proposal covers the first render of `idiomatic.ryo/language`, `file-recognition`, `contract` and `benchmark`. In an isolated workspace with `idiomatic.ryo/language-crate` placed at `providers/{lang}`, run this command.

```sh
tm scaffold language-crate --at providers/grove --set library=willow --set relation=paths --set sample=sample.grove
```

This first render groups related modules and omits their declaration files. TM leaves the six evidence files listed below for the author to supply.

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
│   │   ├── syntax/{constants,factory,service,service_test,types}.rs
│   │   └── tokens/
│   ├── fixtures/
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

The first render leaves Cargo dependency tables and parser import lists empty. Bind the interfaces, factories, traversal storage, provider vocabulary, parser behavior, schema conversion, independent fixture expectations and tests. The adapter directory name does not select a crate.

The path classifier receives its instruments through `domain::language::factory::new`. The walk retains typed ports and reusable scratch. Its recognition operation delegates to the supplied classifier. Fill in parser capabilities, worker cleanup, file visits and project relation support. The benchmark’s `BenchmarkService::new` receives a reader bound before timing. Supply the production request, pinned corpus, generated workload and measurement implementation.

## Discovering provider parts

The provider name, domain concepts and collection members are directory names. A directory declaration can contain only the module declarations for its roles. A part with an implementation and a test always has a directory. A flat file per instance is appropriate only for a role whose entire design consists of one file. Parser inputs and reference corpora preserve their original filenames.

```text
src/domain/relations/collections/relations/
├── fixtures/contract.rs
├── {relation}.rs
└── {relation}/
    ├── factory.rs
    ├── item.rs
    └── item_test.rs
```

The module exposes the constructor and hides implementation details.

```rust
pub(crate) mod factory;
mod item;
#[cfg(test)]
mod item_test;
```

The local proof exercises the collection contract and checks the member's expected rows. The production replay and its independent oracle remain separate obligations. An unknown sibling, a missing local proof and a constructor returning the concrete item fail separate checks.

### Provider inventory

The source snapshot at [9d9c142dc](https://github.com/idiomatic-sh/idiomatic/tree/9d9c142dc/projects/ryo/crates/languages/adapters) counts Rust files below each provider's `src/`, immediate directories below `src/domain/`, and implementations under `collections/{collection}/{member}/item.rs`. All providers have both walk and project use cases.

| Provider | Source files | Concepts | Collection items |
|---|---:|---:|---:|
| css | 109 | 8 | 6 |
| go | 311 | 29 | 25 |
| html | 113 | 9 | 8 |
| json | 110 | 9 | 7 |
| markdown | 129 | 12 | 8 |
| python | 655 | 61 | 46 |
| rust | 544 | 37 | 53 |
| toml | 129 | 12 | 7 |
| typescript | 348 | 29 | 36 |
| **Total** | **2,448** | **206** | **196** |

The 196 items comprise 143 relation readers, 27 refinements, 23 manifest readers and 3 links. At this snapshot all 143 relation readers lack a sibling item test. Their centralized row checks and instrumentation tests remain in place.

### Outbound ports and test ownership

Across nine providers, 26 outbound ports have 34 adapter implementations. Each implementation needs a local constructor. The shared syntax contract lives in the language interface. Each additional port declares its own interface. An adapter and its fake both run that port's shared cases.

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

In `src/factory.rs`, build the walk and project once. The edge supplies the instruments, worker dependencies, dictionaries and registrar. The registrar determines the result type. `Instruments` extends `Clone + Send + Sync + 'static` in `tools/perf/instrumentation/interface/src/interface.rs`. Cloning the kit preserves the caller’s instrumentation. The classifier retains only that kit, so it satisfies the walk’s thread and lifetime bounds. This proposed completion omits imports and uses the scaffold’s worker interfaces with the existing `ryo_language::link!` registration form.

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
    let walk = build_walk(instruments.clone(), dependencies);
    let project = build_project(instruments.clone());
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

The registrar chooses the result. Its associated `Pending` type binds the selected workers, project, dictionaries and instruments in the shared crate’s constructor. In the proof, `link!` calls this constructor and invokes `register()` on the resulting session. No dependency enters through the operation.

```rust
// Shared registration contracts
pub trait RegistrationServicePort {
    type Registered;
    fn register(self) -> Self::Registered;
}

pub trait LanguageRegistration<I> {
    type Registered;
    type Pending<'a, W, P, D>: From<(&'a mut Self, W, P, D, I)>
        + RegistrationServicePort<Registered = Self::Registered>
    where
        Self: 'a,
        W: WalkFactoryServicePort<Worker: walk::interface::WalkUseCase<Instruments = I>>,
        P: project::interface::ProjectUseCase,
        D: Dictionaries<Instruments = I>;
}
```

```rust
// Shared language interface crate, src/factory.rs
use crate::project::interface::ProjectUseCase;
use crate::walk::interface::WalkUseCase;
use crate::{Dictionaries, LanguageRegistration, RegistrationServicePort, WalkFactoryServicePort};

pub fn new<I, R, W, P, D>(
    registrar: &mut R,
    walk: W,
    project: P,
    dictionaries: D,
    kit: I,
) -> impl RegistrationServicePort<Registered = R::Registered>
where
    R: LanguageRegistration<I>,
    W: WalkFactoryServicePort<Worker: WalkUseCase<Instruments = I>>,
    P: ProjectUseCase,
    D: Dictionaries<Instruments = I>,
{
    R::Pending::from((registrar, walk, project, dictionaries, kit))
}
```

An ordinary registrar returns a connection. A test registrar can instead return checked results from its configured workers. The isolated proof used a three-value result to verify two visits on one worker and a third visit on a fresh worker.

For typed registration, supply the edge’s own `LanguageRegistration` implementation. It receives the validated `NumberedWalk` and project engine before conversion to a connection. The two calls below illustrate independent choices of inputs.

```rust
let dictionaries = ryo_language::DictionaryFactory::new(kit.clone());
let direct = ryo_grove::factory::new(
    kit, direct_dependencies, dictionaries, &mut OrdinaryRegistration,
)?;

let registered = ryo_grove::factory::new(
    other_kit, registration_dependencies, supplied_dictionaries, &mut registrar,
)?;
```

## From a connection to a worker

The edge chooses the parser, recognition service, visitor and fill dispatcher. It binds the writer to the parser and the syntax reader to the dispatcher. The provider calls `parts()` once per worker. This keeps the scratch allocation local to one worker and the public operation limited to its request.

```rust
// src/factory.rs
fn build_walk<I, D>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<Worker: WalkUseCase<Instruments = I>>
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
        ),
    ));
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

fn build_project<I: Instruments>(instruments: I) -> impl ProjectUseCase {
    crate::inbound::use_cases::project::factory::new(instruments)
}
```

Each implementation owns its factory. There is no factory at the outbound or port level. In `src/outbound/syntax/adapters/willow.rs`, keep the concrete module private and expose the constructor only inside the crate.

```rust
mod adapter;
pub(crate) mod factory;
#[cfg(test)]
mod adapter_test;
```

The local constructor receives the writer and instruments directly. Only Willow’s modules can name the concrete type. The sibling test calls `super::factory::new` and exercises the returned value through the syntax contract.

```rust
// src/outbound/syntax/adapters/willow/factory.rs
use ryo_language::walk::interface::SyntaxOutboundPort;

pub(crate) fn new<I, W>(instruments: I, writer: W) -> impl SyntaxOutboundPort<I>
where
    I: Instruments,
    W: TreeWriteServicePort<I>,
{
    super::adapter::SyntaxWillowAdapter::new(instruments, writer)
}

// src/outbound/syntax/adapters/willow/adapter.rs
pub(super) struct SyntaxWillowAdapter<I, W> {
    instruments: I,
    writer: W,
}

impl<I, W> SyntaxWillowAdapter<I, W> {
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self { instruments, writer }
    }
}
```

Each domain service and use case also has one local constructor. The parent module declares `pub(crate) mod factory;` alongside a private `mod service;` or `mod use_case;`. These constructors receive direct dependencies.

```rust
// src/domain/language/factory.rs
pub(crate) fn new<I: Instruments>(instruments: I) -> impl LanguageServicePort + Send + Sync + 'static {
    super::service::LanguageService::new(instruments)
}

// src/domain/syntax/factory.rs
pub(crate) fn new<I: Instruments, C: Cells>(instruments: I, cells: C) -> impl SyntaxServicePort {
    super::service::SyntaxService::new(instruments, cells)
}

// src/inbound/use_cases/project/factory.rs
pub(crate) fn new<I: Instruments>(instruments: I) -> impl ProjectUseCase {
    super::use_case::ProjectUseCaseImpl::new(instruments)
}

// src/inbound/use_cases/walk/factory.rs
pub(crate) fn new<I, S, L, V, F>(
    instruments: I,
    parts: ryo_language::WalkWorkerParts<S, L, V, F>,
) -> impl ryo_language::walk::interface::WalkUseCase<Instruments = I>
where
    I: ryo_language::Instruments,
    S: ryo_language::walk::interface::SyntaxOutboundPort<I>,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    V: ryo_language::ParsedVisitServicePort,
    F: ryo_language::FillDispatch<Recorder = I>,
{
    let ryo_language::WalkWorkerParts { parser, language, visit, fills, scratch } = parts;
    let ports = super::use_case::WalkPorts { syntax: parser, instruments, language, visit, fills };
    super::use_case::WalkUseCaseImpl::new(ports, scratch)
}
```

The consumer owns these contracts. `WalkDependenciesServicePort` describes the caller’s choices. Its associated `Bound` type uses Rust’s `From` constructor to bind those choices and a tuple of private factory functions once. No operation accepts another service. The provider passes function items under static dispatch. The concrete types never appear in the caller’s API.

```rust
pub struct WalkWorkerParts<P, L, V, F> {
    pub parser: P,
    pub language: L,
    pub visit: V,
    pub fills: F,
    pub scratch: WalkScratch,
}
pub trait WalkDependenciesServicePort<I: Instruments>: Sized {
    type Writer: TreeWriteServicePort<I>;
    type Cells: Cells;
    type Catalog: Catalog;
    type Syntax<S: SyntaxServicePort>: SyntaxServicePort;
    type Bound<B: WalkBuildersServicePort<I, Self>>: From<(Self, B)> + BoundWalkServicePort<I>;
}

pub trait WalkBuildersServicePort<I: Instruments, D: WalkDependenciesServicePort<I>> {
    type Parser: walk::interface::SyntaxOutboundPort<I>;
    type Language: walk::interface::LanguageServicePort + Send + Sync + 'static;
    type Syntax: SyntaxServicePort;
    type Fills: FillDispatch<Recorder = I>;
    fn parser(&self) -> &impl Fn(I, D::Writer) -> Self::Parser;
    fn language(&self) -> &impl Fn(I) -> Self::Language;
    fn syntax(&self) -> &impl Fn(I, D::Cells) -> Self::Syntax;
    fn fills(&self) -> &impl Fn(I, D::Catalog, D::Syntax<Self::Syntax>) -> Self::Fills;
}

pub trait BoundWalkServicePort<I: Instruments> {
    type Parser: walk::interface::SyntaxOutboundPort<I>;
    type Language: walk::interface::LanguageServicePort + Send + Sync + 'static;
    type Visit: ParsedVisitServicePort;
    type Fills: FillDispatch<Recorder = I>;
    fn parts(&self) -> WalkWorkerParts<Self::Parser, Self::Language, Self::Visit, Self::Fills>;
}
pub trait WalkFactoryServicePort {
    type Worker;
    fn worker(&self) -> Self::Worker;
}
impl<F, T> WalkFactoryServicePort for F
where
    F: Fn() -> T,
{
    type Worker = T;
    fn worker(&self) -> T {
        self()
    }
}
```

The shared crate implements the builders trait on the tuple in the order shown in `build_walk`. The edge can use all four factories or supply its own components. For example, the following excerpt shows how to replace the parser without changing the other bindings. The caller’s associated parser type implements the shared parser contract. The caller owns the writer, cells, catalog, visit and scratch factories.

```rust
fn parts(&self) -> WalkWorkerParts<Self::Parser, Self::Language, Self::Visit, Self::Fills> {
    let kit = self.kit.clone();
    let parser = test_parser::factory::new(kit.clone(), self.writer.create());
    let language = (self.builders.language())(kit.clone());
    let syntax = (self.builders.syntax())(kit.clone(), self.cells.create());
    let fills = (self.builders.fills())(kit, self.catalog.create(), syntax);
    WalkWorkerParts {
        parser,
        language,
        visit: self.visitors.create(),
        fills,
        scratch: self.scratch.create(),
    }
}
```

**Migration gap.** These are proposed public contracts. The proof used a simplified catalog and operation bodies. The shared crate must own the production contracts and every provider must use those exact traits. The constructor passes private factories to the caller’s selection type. The provider still exports only `factory::new`.

## Fill dispatch

Every walk needs the fills reader. The project use case has no such dependency. The reader owns its service behind `mod service;` and exposes `pub(crate) mod factory;`. Its interface extends `FillDispatch`, which the walk consumes. Here `Catalog` denotes the catalog contract supplied by the worker dependencies.

```rust
// src/inbound/use_cases/walk/readers/fills/interface.rs
pub(crate) trait FillsServicePort: ryo_language::FillDispatch {
    fn fill(&self, request: FillRequest) -> Result<FillRows, FillError>;
}

// src/inbound/use_cases/walk/readers/fills/factory.rs
pub(crate) fn new<I, C, S>(
    instruments: I, catalog: C, syntax: S,
) -> impl super::interface::FillsServicePort<Recorder = I>
where
    I: Instruments,
    C: Catalog,
    S: SyntaxServicePort,
{
    super::service::FillsService::new(instruments, catalog, syntax)
}
```

## Additional services and readers

A vocabulary with operations follows the same pattern as syntax. Plain vocabulary data remains in `types.rs`. A reader's `composition.rs` holds reader declarations. If that reader has a service, its factory sits beside the private `service.rs`. The following examples use proposed vocabulary and format contracts. Each code fragment belongs to the file named above it.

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

## Runtime requests and failures

This example uses a stand-in parser that returns a tree directly. `WalkScratch::try_copy_from` writes into existing storage and returns `WalkError` if the source exceeds capacity. The visitor borrows the event data only for this call. The visitor returns `Result<(), WalkError>`, so a refusal passes through unchanged.

```rust
fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
    let tree = self.ports.syntax.read(SyntaxSource(request.source));
    self.scratch.try_copy_from(request.source)?;
    let file = Event {
        kit: self.ports.instruments.id(),
        reader: self.ports.fills.kit(),
        writer: tree.writer,
        parser: tree.kit.id(),
        contents: &tree.contents,
        scratch: &self.scratch,
    };
    self.ports.visit.visit(file)
}
```

The caller resets scratch before returning either outcome. This wrapper converts a failure into its own `RunError` after cleanup.

```rust
enum RunError { Walk(WalkError) }

fn run(worker: &mut impl WalkUseCase, request: WalkRequest<'_>) -> Result<(), RunError> {
    let result = worker.walk(request);
    worker.reset_after_file();
    result.map_err(RunError::Walk)
}
```

## Shared syntax behavior

Both generated tests run local cases and call the same checker in `src/outbound/syntax/fixtures/contract.rs`. Fill the writer slot with the configured test writer. The adapter test uses the component factory and the fake test supplies its own scripted implementation.

```rust
// adapters/willow/adapter_test.rs
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    let writer = compile_error!("TM: supply the test tree writer configured with QuietKit");
    let mut subject = super::factory::new(QuietKit, writer);
    check(&mut subject);
}
```

```rust
// fixtures/fake_test.rs
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    let writer = compile_error!("TM: supply the test tree writer configured with QuietKit");
    let mut subject = SyntaxFake::new(writer);
    check(&mut subject);
}
```

The shared cases cover valid and incomplete text. State the expected tree, spans and recovery diagnostics independently of the parser. The runner accepts a mutable closure so each case can use the configured writer. Once all comparisons pass, the checker records the concrete subject. TM requires both calls and CI checks the passing test, checker and subject.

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
python3 ci/scripts/checks/component_replays.py --package idiomatic-sh-ryo-css --case project.primary_role
python3 ci/scripts/checks/replay_audit.py --package idiomatic-sh-ryo-css --case project.primary_role
```

## Constructor checks

The TM scenarios reject a missing or bypassed worker builder, substituted dependencies, and a replaced dictionary or registrar. The shared constructor check recognizes direct named arguments to a qualified macro returned from a factory. The provider check verifies the particular registration macro. Neither check proves what expanded code does.

The isolated Rust 2024 proof compiled a shared contract, a provider and an external caller. It used generated parser, language, syntax, walk and project constructors. The baseline invoked all four provider factories and each replacement skipped the corresponding factory. The caller registered a baseline and swapped the parser, recognition service, syntax reader and fill dispatcher one at a time. Each binding ran three visits across two workers with exact trace assertions. A direct import of the private inbound factory failed with E0603. The walk constructor eliminated the four dependency-parameter findings on the earlier selector method. The original registration method had three more dependency findings. Moving those inputs to the shared constructor reduced the isolated interface check to zero and reproduced all five traces byte for byte. The experiment used stand-in contracts and simplified operations. It did not run the production registration macro, real parsers or allocation checks.

## Migrating existing language providers

`Keys::intern_key` now returns `InternedKey`. A failed reservation has no valid representative. On `InternedKey::Refused` or `KeyWordPush::IndexPartial`, withhold all classes from the file, report the incomplete relation, and call `clear_keys` before reusing the index.

Implement `ProjectUseCase::entry_source` in place of the old `ProjectUseCase::project_entries`. Return `ProjectEntrySource::Absent` when the provider needs no extra observations. Otherwise return `ProjectEntrySource::Provider(self, writer)`. The writer appends paths without disturbing earlier providers' entries. The linked engine supplies its instrument kit and counts the appended paths before sorting and deduplication. Callers of `ProjectEngine::project_entries` keep the same interface.
