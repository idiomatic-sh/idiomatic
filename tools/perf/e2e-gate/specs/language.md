# Language provider scaffold

This proposal covers the first render of `idiomatic.ryo/language`, `file-recognition`, `contract` and `benchmark`. In an isolated workspace with `idiomatic.ryo/language-crate` placed at `providers/{lang}`, run this command.

```sh
tm scaffold language-crate --at providers/grove --set library=willow --set relation=paths
```

This view groups related modules.

```text
providers/grove/
├── Cargo.toml
├── README.md
├── tastemaker.toml
├── benchmarks/provider/bench.rs
├── src/
│   ├── lib.rs
│   ├── factory.rs
│   ├── tastemaker.toml
│   ├── cases.rs
│   ├── domain/
│   │   ├── extras/
│   │   ├── language/{factory,interface,service}.rs
│   │   ├── nodes/
│   │   ├── relations/collections/relations/
│   │   ├── syntax/{factory,interface,service}.rs
│   │   └── tokens/
│   ├── fixtures/
│   ├── inbound/use_cases/
│   │   ├── project/{factory,use_case}.rs
│   │   └── walk/{factory,use_case}.rs
│   └── outbound/syntax/
│       ├── interface.rs
│       ├── types.rs
│       ├── adapters/willow.rs
│       ├── adapters/willow/
│       │   ├── factory.rs
│       │   ├── adapter.rs
│       │   └── adapter_test.rs
│       └── fixtures/
└── tests/
    ├── allocation.rs
    ├── conformance.rs
    ├── routes.rs
    ├── support.rs
    └── fixtures/
        ├── corpus/
        ├── relations/paths/expected.rs
        ├── standard/
        └── suite/
```

The first render leaves Cargo dependency tables and parser import lists empty. Bind the interfaces, factories, traversal storage, provider vocabulary, parser behavior, schema conversion, independent fixture expectations and tests. The adapter directory name does not select a crate.

The path classifier receives its instruments through `domain::language::factory::new`. The walk retains typed ports and reusable scratch. Its recognition operation delegates to the supplied classifier. Fill in parser capabilities, worker cleanup, file visits and project relation support. The benchmark’s `BenchmarkService::new` receives a reader bound before timing. Supply the production request, pinned corpus, generated workload and measurement implementation.

## Public construction

The edge calls `factory::new` for both ordinary connections and typed registration. These declarations in `src/lib.rs` keep the implementations inside the provider.

```rust
pub mod factory;
pub(crate) mod inbound;
pub(crate) mod outbound;
mod domain;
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

For an ordinary connection, the edge can implement the same conversion as the default branch of `ryo_language::link!`. This small registrar lives with the caller.

```rust
struct OrdinaryRegistration;

impl<I: Instruments> LanguageRegistration<I> for OrdinaryRegistration {
    type Registered = LanguageConnection<I>;

    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, I, D>,
        project: P,
    ) -> Self::Registered
    where
        W: ryo_language::walk::interface::WalkUseCase<Instruments = I>,
        D: Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static,
    {
        RegisteredWalk::into_connection(walk, name, build, project)
    }
}
```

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

If a provider needs walk settings, accept the typed settings as the fifth argument to `factory::new` and forward them as the third argument to `build_walk`. Grove needs only the instruments and dependencies for this step. The private `build_walk` in `src/factory.rs` selects Willow’s local constructor. The caller’s dependency implementation supplies each worker’s writer, visitor, cells, catalog and preallocated scratch in one call. This extends the proposed worker interface. `WalkScratch` is a shared input type visible to the edge. The example uses a fill reader under `walk/readers/fills`, which the first render does not generate. The outbound module stays private to the crate.

```rust
fn build_walk<I: Instruments, D: WalkDependenciesServicePort<I>>(
    instruments: I,
    dependencies: D,
) -> WalkFactory<I, D, impl WalkUseCase<Instruments = I>> {
    WalkFactory {
        dependencies,
        instruments,
        build: |kit, parts| {
            let WalkWorkerParts { writer, visit, cells, catalog, scratch } = parts;
            let parser = crate::outbound::syntax::adapters::willow::factory::new(kit.clone(), writer);
            let language = crate::domain::language::factory::new(kit.clone());
            let syntax = crate::domain::syntax::factory::new(kit.clone(), cells);
            let fills = crate::inbound::use_cases::walk::readers::fills::factory::new(
                kit.clone(), catalog, syntax,
            );
            crate::inbound::use_cases::walk::factory::new(parser, kit, language, visit, fills, scratch)
        },
    }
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
use crate::outbound::syntax::interface::SyntaxOutboundPort;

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
pub(crate) fn new<I: Instruments>(instruments: I) -> impl LanguageServicePort {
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
pub(crate) fn new<S, I, L, V, F>(
    syntax: S, instruments: I, language: L, visit: V, fills: F, scratch: WalkScratch,
) -> impl WalkUseCase<Instruments = I>
where
    S: SyntaxOutboundPort<I>,
    I: Instruments,
    L: LanguageServicePort + Send + Sync + 'static,
    V: ParsedVisitServicePort,
    F: FillDispatch<Recorder = I>,
{
    let ports = super::use_case::WalkPorts { syntax, instruments, language, visit, fills };
    super::use_case::WalkUseCaseImpl::new(ports, scratch)
}
```

The provider keeps the worker type generic. One call to `parts()` pairs the writer and visitor for each worker. The builder transfers the caller’s scratch to that worker once. This proposal puts the visitor's generic parameter on its operation so its contract can accept parsed files without naming the private worker type.

```rust
// src/factory.rs
struct WalkFactory<I: Instruments, D: WalkDependenciesServicePort<I>, T> {
    instruments: I,
    dependencies: D,
    build: fn(I, WalkWorkerParts<D::Writer, D::Visit, D::Cells, D::Catalog>) -> T,
}

impl<I, D, T> WalkFactoryServicePort for WalkFactory<I, D, T>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
    T: WalkUseCase<Instruments = I>,
{
    type Worker = T;

    fn worker(&self) -> Self::Worker {
        (self.build)(self.instruments.clone(), self.dependencies.parts())
    }
}
```

## Fill dispatch

The proposed reader owns its service behind `mod service;` and exposes `pub(crate) mod factory;`. Its interface extends `FillDispatch`, which the walk consumes. Here `Catalog` denotes the catalog contract supplied by the worker dependencies.

```rust
// src/inbound/use_cases/walk/readers/fills/interface.rs
pub(crate) trait FillsServicePort: FillDispatch {}

// src/inbound/use_cases/walk/readers/fills/factory.rs
pub(crate) fn new<I, C, S>(
    kit: I, catalog: C, syntax: S,
) -> impl super::interface::FillsServicePort<Recorder = I>
where
    I: Instruments,
    C: Catalog,
    S: SyntaxServicePort,
{
    super::service::FillsService::new(kit, catalog, syntax)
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

The crate factory supplies the reader to the worker's fill dispatch when the provider selects this reader. Neither constructor needs the worker's other ports.

```rust
// src/factory.rs, inside the selected worker builder
let nodes = crate::domain::nodes::factory::new(kit.clone());
let reader = crate::inbound::use_cases::walk::readers::format::factory::new(nodes);
```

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

## Constructor checks

The native Tastemaker scenarios passed for the provider, its factory wiring and the benchmark. They check that `factory::new` calls each builder once, passes the selected values to one qualified `ryo_language::link!` invocation and forwards the worker dependencies unchanged. Substituting dictionaries, a registrar, the dependency factory or walk settings produced findings. These checks inspect Rust syntax. The production `NumberedWalk::from_walk` still needs a compatible walk implementation for the proposed worker factory.

The following smoke test predates the expanded worker inputs and borrowed event example. A fresh Grove scaffold generated the crate factory and five local factories. An isolated Rust 2024 executable used the generated `src/factory.rs` with its import, scratch and registration slots filled. The five internal modules, provider traits and registration callback were stand-ins. One registrar returned a tuple and the other returned a string. Each exercised two workers with matching writer and visitor identities and the caller’s instruments. Obtaining the visitor from a second `parts()` call failed the identity assertion. This trial did not verify the additional reader, caller-supplied cells, catalog or scratch, per-file allocations, the production link macro, parser or full provider.
