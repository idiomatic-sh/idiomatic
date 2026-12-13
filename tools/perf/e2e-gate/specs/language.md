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
│   │   ├── language/
│   │   ├── nodes/
│   │   ├── relations/collections/relations/
│   │   ├── syntax/
│   │   └── tokens/
│   ├── fixtures/
│   ├── inbound/use_cases/
│   │   ├── project/
│   │   └── walk/
│   └── outbound/syntax/
│       ├── factory.rs
│       ├── interface.rs
│       ├── types.rs
│       ├── adapters/willow/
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

The path classifier receives its instruments through `LanguageService::new`. The walk retains typed ports and reusable scratch. Its recognition operation delegates to the supplied classifier. Fill in parser capabilities, worker cleanup, file visits and project relation support. The benchmark’s `BenchmarkService::new` receives a reader bound before timing. Supply the production request, pinned corpus, generated workload and measurement implementation.

## Public construction

The `language@0.5.26` template exposes one module for linking and registration. These declarations in `src/lib.rs` keep the implementations inside the provider.

```rust
pub mod factory;
pub(crate) mod inbound;
pub(crate) mod outbound;
mod domain;
```

The following excerpts show proposed completions for Grove. The first scaffold leaves binding slots. The isolated worker trial used a stand-in `connect` function and placed both entry points in the library root. Here they use the template’s `ryo_language::link!` form in `src/factory.rs`. Imports are omitted.

```rust
pub fn linked<I: Instruments, D: WalkDependenciesServicePort<I>>(
    instruments: I,
    dependencies: D,
) -> Result<LanguageConnection<I>, FixedNamesError> {
    let walk = build_walk(instruments.clone(), dependencies);
    let project = build_project(instruments.clone());
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        dictionaries: ryo_language::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
    )
}

pub fn register<I, D, R>(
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

An external caller can choose either route. This example adapts the trial’s caller to the new module path. The trial’s registrar returns a registration number and a connection. Each caller supplies its own worker dependencies.

```rust
let direct = ryo_grove::factory::linked(Kit(7), direct_dependencies)?;
let mut registrar = Registrar(10);
let (number, registered) = ryo_grove::factory::register(
    Kit(9), registration_dependencies, Dictionary(Kit(899)), &mut registrar,
)?;
```

## From a connection to a worker

The private `build_walk` selects the syntax adapter once. The nested factory in `src/outbound/syntax/factory.rs` constructs that adapter with a writer and the caller’s measuring kit. Only the provider knows the concrete `WalkFactory` type.

```rust
fn build_walk<I: Instruments, D: WalkDependenciesServicePort<I>>(
    instruments: I,
    dependencies: D,
) -> WalkFactory<I, D, D::Writer, impl SyntaxOutboundPort<I>> {
    WalkFactory {
        dependencies,
        syntax: crate::outbound::syntax::factory::willow,
        instruments,
    }
}

fn build_project<I: Instruments>(instruments: I) -> ProjectUseCaseImpl<I> {
    ProjectUseCaseImpl::new(instruments)
}
```

Inside `WalkFactoryServicePort::worker`, one call to `parts()` pairs the writer and visitor. This excerpt uses the trial’s `Readers` and `WalkScratch`. Each worker owns a scratch buffer and reuses it across files.

```rust
fn worker(&self) -> Self::Worker {
    let WalkWorkerParts { writer, visit } = self.dependencies.parts();
    let ports = WalkPorts {
        syntax: (self.syntax)(self.instruments.clone(), writer),
        language: LanguageService::new(self.instruments.clone()),
        fills: Readers(self.instruments.clone()),
        instruments: self.instruments.clone(),
        visit,
    };
    WalkUseCaseImpl::new(ports, WalkScratch::default())
}
```

The generated `src/inbound/use_cases/walk/use_case.rs` keeps `WalkPorts` and the constructor crate-visible. The fields on the worker remain private.

```rust
pub(crate) struct WalkUseCaseImpl<P> {
    ports: P,
    scratch: WalkScratch,
}

impl<P> WalkUseCaseImpl<P> {
    pub(crate) const fn new(ports: P, scratch: WalkScratch) -> Self {
        Self { ports, scratch }
    }
}
```

## Runtime requests and failures

The trial’s `walk` method receives only file data. Its stand-in parser returns a tree directly. The visitor already returns `Result<(), WalkError>`, so a refusal passes through unchanged.

```rust
fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
    let tree = self.ports.syntax.read(SyntaxSource(request.source));
    self.scratch.extend_from_slice(request.source);
    let file = Event {
        kit: self.ports.instruments.id(),
        reader: self.ports.fills.kit(),
        writer: tree.writer,
        parser: tree.kit.id(),
        contents: tree.contents.clone(),
        scratch: self.scratch.clone(),
    };
    self.ports.visit.visit(file)
}
```

The trial connection resets scratch before returning either outcome. This proposed wrapper converts a failure into its own `RunError` after cleanup. The trial returned the original result.

```rust
enum RunError { Walk(WalkError) }

fn run(worker: &mut impl WalkUseCase, source: &[u8]) -> Result<(), RunError> {
    let result = worker.walk(WalkRequest { source });
    worker.reset_after_file();
    result.map_err(RunError::Walk)
}
```

## Verification before the factory move

Released Tastemaker 0.1.4 validated the isolated workspace. Both Cargo dependency tables were empty. The generated Rust files imported only `crate`, `super`, `core` and `std`.

All 185 named slots matched the diagnostics from both `tm check` and Rust. The library test build reached 168 slots, the allocation target reached four and the benchmark reached 13. The other two integration targets also reached the three shared support slots. A second scaffold kept all 80 files. A sibling named `linden`, with adapter `alder` and relation `trees`, produced the same 185 Tastemaker findings without a manifest change.

The three integration targets declare `mod support` and call the shared functions in `tests/support.rs`. Native scenarios reject removal of that declaration in each target. The allocation wrapper has a separate binding slot. Its existing global allocator declaration check stays red until that binding is filled.

The incomplete provider also triggers declaration checks and unresolved Rust types. Fill the bindings, pin the fixture inputs and frozen digests, then run the completed provider’s compilation, test and benchmark checks. These integration results remain unverified.

The three targets call the same `support::run` dispatcher. TM requires `tests/support.rs`, the manifest directory wrapper and the dispatcher. Removing the file produced a count finding. The generated project reader selects the supplied kit as the default `Worker<Kit>` and uses the associated worker type for manifest readers.

## Production comparison

At [30edccd56](https://github.com/idiomatic-sh/idiomatic/commit/30edccd56), `asymptote check --tool test-language/json` passed on the current JSON provider. The full TM scan showed 92 findings under JSON including 60 declaration mismatches. The current walk interface passes the writer, scratch and visitor on each call. The scaffold binds these when constructing a worker, then calls `walk(&mut self, request)`. The production contract, providers and their callers need to change together. The existing provider tests cannot verify that future contract.


## Worker construction proof

An isolated caller exercised both generated routes with proposed interfaces and a stand-in parser. The trial filled 58 slots across 20 generated modules and left unrelated provider modules out of the build. Each route created two workers. The caller checked distinct writers and visitors, instrument selection, supplied dictionaries, visit refusal and scratch reuse after refusal. Swapping visitors failed both routes. Disabling scratch reset failed both. Restoring the generated wiring passed again.

The dependency interface must guarantee a visitor compatible with every worker the factory constructs. The trial used a generic implementation of `ParsedVisitServicePort<W>` for the supplied visitor. Removing that guarantee failed compilation. Constraining only the factory left both entry points unable to construct it. The complete provider, real parser and production link macro remain unverified.
