# Language provider scaffold

This proposal covers the first render of `idiomatic.ryo/language`, `file-recognition`, `contract` and `benchmark`. In an isolated workspace with `idiomatic.ryo/language-crate` placed at `providers/{lang}`, run this command.

```sh
tm scaffold language-crate --at providers/grove --set library=willow --set relation=paths
```

The command wrote 79 files. This view groups related modules.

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

Release Tastemaker 0.1.4 validated all 358 versions in the isolated workspace. Both Cargo dependency tables were empty. The generated Rust files imported only `crate`, `super`, `core` and `std`.

All 182 named slots matched the diagnostics from both `tm check` and Rust, including repeated messages. A library test build reached 166 slots. The three standalone test executables reached one each, and the benchmark reached 13. Repeating the scaffold kept all 79 files. A second provider named `linden`, with adapter `alder` and relation `trees`, produced the same 182 Tastemaker findings without a manifest change.

The incomplete provider also triggers declaration checks and unresolved Rust types. Fill the bindings, pin the fixture inputs and frozen digests, then run the completed provider’s compilation, test and benchmark checks. These integration results remain unverified.
