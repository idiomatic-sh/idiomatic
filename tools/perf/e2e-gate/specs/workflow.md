# Rust workflow proposal

The workflow crate composes `idiomatic.arch/nu-hex`. In an isolated workspace with the spec registered at `workflows/{workflow}`, name the inbound operation and the application service independently. Generate the optional parts explicitly.

```sh
tm scaffold idiomatic.arch/nu-hex --at workflows/atlas --set application=weigh --set use-case=plan --set port=archive
tm scaffold idiomatic.arch/application-service --at workflows/atlas/src/application/weigh
tm scaffold idiomatic.arch/use-case --at workflows/atlas/src/inbound/use_cases/plan
```

```text
workflows/atlas
└── src
    ├── application
    │   ├── weigh
    │   │   ├── interface.rs
    │   │   ├── service.rs
    │   │   └── service_test.rs
    │   └── weigh.rs
    ├── application.rs
    ├── composition.rs
    ├── inbound
    │   ├── use_cases
    │   │   ├── plan
    │   │   │   ├── acceptance.feature
    │   │   │   ├── acceptance.rs
    │   │   │   ├── errors.rs
    │   │   │   ├── fixtures
    │   │   │   │   └── contract.rs
    │   │   │   ├── fixtures.rs
    │   │   │   ├── interface.rs
    │   │   │   ├── service.rs
    │   │   │   ├── service_test.rs
    │   │   │   ├── types.rs
    │   │   │   ├── use_case.rs
    │   │   │   └── use_case_test.rs
    │   │   └── plan.rs
    │   └── use_cases.rs
    ├── inbound.rs
    ├── outbound.rs
    └── outbound/
        ├── archive.rs
        └── archive/
```

**Application service.** `WeighService::new(dependency, kit)` retains the collaborator and instruments. Bind the collaborator trait and the operation’s actual request, report and error types. Implement the service contract with a request-only method. Supply the behavioral proof through that contract.

**Inbound use case.** `PlanUseCaseImpl::new(operation, kit)` binds the operation and instruments once. `PlanUseCase::plan(&self, request)` accepts only caller data. Define `PlanRequest`, `PlanReport` and `PlanError`, implement orchestration and translate the result into the inbound vocabulary. Select implementations at composition. No name links `plan` to `weigh` automatically. Keep the optional local service and its proof only for an implementation private to this use case.

**Evidence.** Supply accepted and refused cases in `fixtures/contract.rs`, exercise the injected subject, supply the acceptance steps and populate the feature examples. Check each remaining slot with `tm check`. After filling and wiring the crate, run the owning crate’s tests. To verify independent discovery, repeat the commands under `workflows/stream` with `pace` and `order`. Omitting `--set application=…` skips the application namespace.

## Outbound port and adapter

The owning workflow discovers the port and its adapters by directory. Run these commands from the workspace root. Scaffold the implementation before generating the factory so it can name the constructor.

```sh
tm scaffold idiomatic.arch/port/interface --at workflows/atlas/src/outbound/archive
tm scaffold idiomatic.arch/adapter --at workflows/atlas/src/outbound/archive/adapters/disk
tm scaffold adapter-module --at workflows/atlas/src/outbound/archive --set implementation=disk
tm scaffold idiomatic.arch/port/adapters --at workflows/atlas/src/outbound/archive
tm scaffold port --at workflows/atlas/src/outbound/archive
tm scaffold port-module --at workflows/atlas --set port=archive
tm scaffold outbound --at workflows/atlas --set port=archive
```

```text
src/outbound/archive/
├── adapters.rs
├── adapters/
│   ├── disk.rs
│   └── disk/
│       ├── adapter.rs
│       ├── adapter_test.rs
│       └── settings.rs
├── errors.rs
├── factory.rs
├── fixtures.rs
├── fixtures/
│   ├── contract.rs
│   ├── fake.rs
│   └── fake_test.rs
├── interface.rs
└── types.rs
```

`ArchiveOutboundPort::archive(&self, request: ArchiveRequest)` returns `Result<ArchiveReport, ArchiveError>`. Fill the public data fields and typed failures. The composition root supplies settings, a client and instruments to `factory::disk`, which calls `ArchiveDiskAdapter::new` and returns `impl ArchiveOutboundPort`. Bind the owner’s data and error types, implement the operation and map failures into the port error.

The fake and real adapter both call the port's `fixtures::contract::check` in tests. Supply independent success and failure expectations, implement the fake and bind the real test dependencies. Register the modules in the owning crate. Run `tm check` and `cargo test` there. TM checks the owner binding, factory shape, plain data, error declaration, contract calls and each open slot. The existing filled error declaration requires `thiserror::Error`.

## Verification

Two independent workflows generated 35 files each. After adding a library root declaring private application and outbound modules and public inbound and composition modules, both TM and a Rust test build rejected all 53 named blanks in each workflow. A second scaffold preserved the file hashes. The test build caught a missing link to the acceptance module during development. The generated module now includes that test.

The first render has no third-party imports. Filled error declarations still require a binding for the error derive. Production integration remains open.

## Filled example

An isolated workflow filled all 35 files and added an optional connection wrapper for a caller-supplied file. The composition root supplied the same instruments to the disk adapter, application service and inbound operation. The optional local service implements the application contract’s `weigh` method. Its name must match that contract when filling the scaffold.

TM passed with zero suppressions. Seven Rust tests, a public caller doctest and four compile-fail doctests passed. The tests included the fake and real disk adapter through the same contract and a three-step Cucumber scenario. Scaffolding again preserved every source file hash.

A separate caller read the byte 42 through the public operation and received a weight of 84. Reading past the end returned `PlanError::Missing`. The alternate implementation returned 61 for the same request. Importing either service, the inbound implementation or the disk adapter failed with E0603.

Changing the multiplier from two to three failed the application test, inbound contract and acceptance scenario with 126 instead of 84. Restoring it returned the suite to green. This example used Unix positional reads. The shared case runner warned about two unused variants.
