# Ryo crate designs

Start with [the external caller experiment](composition.md) to see the edge swap an entire service and a nested dependency. [Atlas](workflow.md#public-contract-and-construction) shows the original single-crate graph. The final caller chooses the dependencies on the public contract, the settings and the instruments. Production, replay and profiling enter through the same constructor.

```rust
// The edge opens the client and selects the offset and kit.
let planner = atlas::factory::new(client, offset, kit);
let report = planner.plan(request)?;
```

```rust
// atlas/src/factory.rs
pub fn new(
    client: impl std::io::Read + std::io::Seek,
    offset: ArchiveOffset,
    kit: impl Instruments,
) -> impl PlanUseCase {
    let archive = positional::factory::new(client, ArchivePosition(offset.0), kit.clone());
    let operation = weigh::factory::new(archive, kit.clone());
    plan::factory::new(operation, kit)
}
```

```rust
// atlas/src/application/weigh.rs
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;

// atlas/src/application/weigh/factory.rs
pub(crate) fn new(
    archive: impl ArchiveOutboundPort,
    kit: impl Instruments,
) -> impl WeighServicePort {
    super::service::WeighService::new(archive, kit)
}
```

The crate exports one `factory::new`. Each injectable component exposes one crate-private `factory::new`, and its implementation module stays private. The component returns a contract. Callers cannot select a concrete service by importing an internal file. Operations receive runtime data only. Borrow inputs when the caller retains ownership, use nominal types for settings, and keep dispatch static. The layers themselves require no runtime registry or heap allocation. Individual collaborators may allocate. The [instrumentation contract](../../instrumentation/interface/src/interface.rs) requires `Clone + Send + Sync + 'static`, so each component can receive a handle to the same recorder.

## Where the original Atlas example stops

| Scope | What the caller supplies | What stays fixed |
|---|---|---|
| Program or crate | A file or cursor, the starting offset and the instruments | Atlas binds its positional adapter, weighing service and use case |
| Application service test | An implementation of `ArchiveOutboundPort` and the instruments | The real weighing service |
| Inbound component test | An implementation of `WeighServicePort` and the instruments | The real plan use case |

The operation is an instance passed to `plan::factory::new`. The edge cannot pass a different weighing algorithm to the current public Atlas constructor. The [external caller experiment](composition.md#construction) fixes this by accepting the public domain contract. Never export an application module merely to make a test possible.

```rust
// src/application/weigh/service_test.rs
use super::interface::WeighServicePort;
use super::types::{WeighReport, WeighRequest};

#[test]
fn doubles_the_first_byte() {
    let archive = crate::outbound::archive::fixtures::fake::ArchiveFake;
    let operation = super::factory::new(archive, instrumentation::Off);
    assert_eq!(operation.weigh(WeighRequest(0)), Ok(WeighReport(84)));
}
```

## Review by role

| Architecture spec | Ryo placement | Libraries | Proposal |
|---|---|---:|---|
| [nu-hex](../../../../tastemaker/specs/nu-hex) | [workflow-crate](../../../../projects/ryo/tastemaker/specs/workflow-crate) | 2 | [Workflow with inbound use cases, application, domain and outbound ports](workflow.md) |
| [domain](../../../../tastemaker/specs/domain) | [domain-crate](../../../../projects/ryo/tastemaker/specs/domain-crate) | 8 | [Domain services and collections](domain.md) |
| [domain-adapter](../../../../tastemaker/specs/domain-adapter) | [domain-adapter-crate](../../../../projects/ryo/tastemaker/specs/domain-adapter-crate) | 3 | [Contract implementations and storage](domain-adapter.md) |
| [language](../../../../projects/ryo/tastemaker/specs/language) | [language-crate](../../../../projects/ryo/tastemaker/specs/language-crate) | 9 | [Language providers](language.md) |
| [cli](../../../../tastemaker/specs/cli) | [cli-crate](../../../../projects/ryo/tastemaker/specs/cli-crate) | 1 | [CLI and commands](cli.md) |
| [sdk](../../../../tastemaker/specs/sdk) | [sdk-crate](../../../../projects/ryo/tastemaker/specs/sdk-crate) | 1 | [SDK and entries](sdk.md) |

[Executable collection items](collections.md) and [nested services](domain.md#nested-services) follow the same pattern wherever they occur. See the [placement audit](placements.md) for the full resolved inventory and the distinction between a domain feature and a mandatory component.

## Evidence

The [versioned rules and scaffolds](https://github.com/idiomatic-sh/idiomatic/commit/ce8bc2a8f5f149b0689ab6f587195ef73cb6565b) now accompany these proposals. See the [inventory](inventory.md) for the change from 10,377 to 10,400 findings on unchanged production code. The [work queue](../PLAN.md#spec-work-queue) separates local verification, remote checks and migration.

The workflow, domain and domain adapter guides include isolated Rust checks. The language smoke test substitutes a parser and registration code. The CLI and SDK examples compile as single files. These checks do not establish a passing Ryo build.

For Atlas, 40 alternating pairs of clean library compilations with prebuilt dependencies showed a median paired change of +0.96 ms (+1.55%) for the three component factories. The two builds produced identical 12,384-byte assembly files for the same cursor-backed operation with instrumentation off. This is a local rustc 1.98.0 AArch64 experiment at optimization level 3, with four warm-up pairs discarded. It measures neither incremental compilation nor the full Ryo workspace.
