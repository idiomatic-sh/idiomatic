# Language provider scaffold

This proposal covers the first render of `idiomatic.ryo/language`, `file-recognition`, `contract` and `benchmark`. In an isolated workspace with `idiomatic.ryo/language-crate` placed at `providers/{lang}`, run this command.

```sh
tm scaffold language-crate --at providers/grove --set library=willow --set relation=paths
```

The command wrote 80 files. This view groups related modules.

```text
providers/grove/
├── Cargo.toml
├── README.md
├── tastemaker.toml
├── benchmarks/provider/bench.rs
├── src/
│   ├── lib.rs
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

Both `linked` and `register` call `build_walk` and `build_project`. Each worker receives a fresh writer and visitor from the caller’s factory. The syntax adapter stores the supplied writer and instruments in its constructor. Its `read` operation takes only the source. The registration path takes the caller’s dictionaries and registrar.

The first render leaves Cargo dependency tables and parser import lists empty. Bind the interfaces, factories, traversal storage, provider vocabulary, parser behavior, schema conversion, independent fixture expectations and tests. The adapter directory name does not select a crate.

The path classifier receives its instruments through `LanguageService::new`. The walk retains typed ports and reusable scratch. Its recognition operation delegates to the supplied classifier. Fill in parser capabilities, worker cleanup, file visits and project relation support. The benchmark’s `BenchmarkService::new` receives a reader bound before timing. Supply the production request, pinned corpus, generated workload and measurement implementation.

## Verification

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
