# Which roles own a factory?

This review covers the 58 spec versions in the [Ryo lock](../../../../projects/ryo/tastemaker.lock). The six crate designs compose smaller reusable specs. Two versions of `concept` are active.

## One rule for construction

| Role | Required construction and boundary | Example |
|---|---|---|
| Library of any of the six designs | One public `src/factory.rs` with one `pub fn new`. Accept typed edge inputs. Return the public contract. | [Atlas](workflow.md#public-contract-and-construction) |
| Inbound use case | `use_cases/<operation>/factory.rs` returns the use case. Keep `use_case.rs` private. Only the inbound request, result and errors cross the crate boundary. | [Plan](workflow.md#returning-the-plan) |
| Application service | `application/<operation>/factory.rs` accepts its immediate collaborators. Hide `service.rs` and translate internal errors at the boundary. | [Weigh](workflow.md#computing-a-weight) |
| Outbound implementation | `outbound/<port>/adapters/<implementation>/factory.rs` returns the port. No additional selector on the port or its parent directory. | [Positional archive](workflow.md#what-each-component-constructs) |
| Domain service, domain adapter, nested service | The crate factory forwards to one crate-private entry. Every independently selected dependency exposes its contract and its own factory. Keep service implementations private. | [Ledger](domain.md#filled-example), [storage](domain-adapter.md#filled-example), [policy](domain.md#nested-services) |
| Executable collection item | Each implementation constructs behind the collection’s shared item trait. Discovery follows the item directory, including nested collections. | [Items](collections.md) |
| Language provider | Construct each walk, project, syntax adapter, classifier, reader and vocabulary service through its component factory. Pass the worker factory down once. | [Grove](language.md#public-construction) |
| CLI command and renderer | The edge chooses the workflow, settings and output. Keep the command and renderer implementations private behind their contracts. | [Lamp](cli.md#how-the-command-receives-its-operation) |
| SDK entry | Bind the chosen operation and typed configuration. Map the internal failure to the public API error. | [Locate](sdk.md#how-the-caller-keeps-a-configured-operation) |

A connection handle, reader or writer that **implements an injectable behavior** follows its implementation role even when named differently. A borrowed byte slice, a record identifier and a returned connection handle that only carries data are values. They have no independent service constructor. An interface, module namespace, schema, error or fixture likewise owns no production construction path. Replay code calls the same constructor as production and can substitute the injected recorder.

## What may be absent?

A domain can have zero collections. The existence of a collection activates its interface and item checks. A pure data concept has no service. Adding a service activates construction, privacy, interface, contract, test and replay obligations. A shared interface is declared once by its owner and implemented by each adapter. An implementation cannot replace it with a local lookalike.

```text
ledger/
├── factory.rs
├── interface.rs
├── service.rs
├── service_test.rs
├── types.rs
└── concepts/
    └── policy/
        ├── factory.rs
        ├── interface.rs
        ├── service.rs
        └── service_test.rs
```

The policy feature can be absent. The four files under an implemented policy belong together. For each rule exercise a second discovered instance, remove one required child and check the diagnostic. Try to import the private implementation from its parent and require Rust to reject it.

## Audit of the resolved definitions

The lock resolves **560 zero-minimum placements and 63 conditional placements**. These counts describe declarations in the specs. One declaration can apply to many components. In particular, 276 zero-minimum placements belong to the benchmark linter. A benchmark may lack a particular source or experiment. Once selected, its reference output, captured cases and verification remain required. The table inventories the declarations. It does not prove each condition is enforced.

| Resolved spec | Zero minimum | Conditional | Review focus |
|---|---:|---:|---|
| [adapter@0.5.14](../../../../tastemaker/specs/adapter/0.5.14/spec.toml) | 12 | 0 | Construction, private implementation and proof for every discovered role |
| [application-service@0.2.17](../../../../tastemaker/specs/application-service/0.2.17/spec.toml) | 7 | 0 | Construction, private implementation and proof for every discovered role |
| [cli@0.15.19](../../../../tastemaker/specs/cli/0.15.19/spec.toml) | 5 | 16 | Discover features and require their complete child roles |
| [collection@0.1.12](../../../../tastemaker/specs/collection/0.1.12/spec.toml) | 5 | 0 | Discover features and require their complete child roles |
| [command@0.3.14](../../../../tastemaker/specs/command/0.3.14/spec.toml) | 3 | 1 | Construction, private implementation and proof for every discovered role |
| [component-evidence@0.1.20](../../../../tastemaker/specs/component-evidence/0.1.20/spec.toml) | 0 | 0 | Require unit tests and replay comparisons from one set of executable roles. |
| [component-factory@0.1.5](../../../../tastemaker/specs/component-factory/0.1.5/spec.toml) | 0 | 0 | Require one constructor that returns the role contract. Keep the implementing type private. |
| [concept@0.2.17](../../../../tastemaker/specs/concept/0.2.17/spec.toml) | 15 | 5 | Construction, private implementation and proof for every discovered role |
| [concept@0.3.19](../../../../tastemaker/specs/concept/0.3.19/spec.toml) | 2 | 0 | Construction, private implementation and proof for every discovered role |
| [concept-checks@0.1.0](../../../../tastemaker/specs/concept-checks/0.1.0/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [concept-roles@0.1.9](../../../../tastemaker/specs/concept-roles/0.1.9/spec.toml) | 23 | 2 | Share service, factory, collection and nested roles. Keep ownership of the top-level trait with the domain. |
| [crate-factory@0.1.7](../../../../tastemaker/specs/crate-factory/0.1.7/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [distribution@0.5.0](../../../../tastemaker/specs/distribution/0.5.0/spec.toml) | 1 | 10 | Checks or packaging without independent production construction |
| [domain-adapter@0.4.22](../../../../tastemaker/specs/domain-adapter/0.4.22/spec.toml) | 1 | 0 | Discover features and require their complete child roles |
| [domain-collection@0.1.9](../../../../tastemaker/specs/domain-collection/0.1.9/spec.toml) | 14 | 0 | Discover features and require their complete child roles |
| [domain-structure@0.1.13](../../../../tastemaker/specs/domain-structure/0.1.13/spec.toml) | 0 | 0 | Check domain concepts, service boundaries and collection paths |
| [entry@0.2.14](../../../../tastemaker/specs/entry/0.2.14/spec.toml) | 5 | 1 | Construction, private implementation and proof for every discovered role |
| [idiomatic-project@0.4.1](../../../../tastemaker/specs/idiomatic-project/0.4.1/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [idiomatic-rust@0.3.17](../../../../tastemaker/specs/idiomatic-rust/0.3.17/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [item@0.1.10](../../../../tastemaker/specs/item/0.1.10/spec.toml) | 4 | 0 | Construction, private implementation and proof for every discovered role |
| [nu-hex@0.7.24](../../../../tastemaker/specs/nu-hex/0.7.24/spec.toml) | 12 | 1 | Discover features and require their complete child roles |
| [pipeline@0.1.0](../../../../tastemaker/specs/pipeline/0.1.0/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [port@0.4.19](../../../../tastemaker/specs/port/0.4.19/spec.toml) | 5 | 0 | Discover features and require their complete child roles |
| [provider-package@0.2.1](../../../../tastemaker/specs/provider-package/0.2.1/spec.toml) | 11 | 1 | Composition of the owning crate and its shared checks |
| [rust-crate@0.2.9](../../../../tastemaker/specs/rust-crate/0.2.9/spec.toml) | 20 | 3 | Composition of the owning crate and its shared checks |
| [rust-product@0.2.2](../../../../tastemaker/specs/rust-product/0.2.2/spec.toml) | 1 | 0 | Composition of the owning crate and its shared checks |
| [sdk@0.3.20](../../../../tastemaker/specs/sdk/0.3.20/spec.toml) | 8 | 0 | Discover features and require their complete child roles |
| [subconcept@0.1.14](../../../../tastemaker/specs/subconcept/0.1.14/spec.toml) | 17 | 2 | Construction, private implementation and proof for every discovered role |
| [use-case@0.3.10](../../../../tastemaker/specs/use-case/0.3.10/spec.toml) | 3 | 3 | Construction, private implementation and proof for every discovered role |
| [benchmark@0.2.25](../../../../projects/ryo/tastemaker/specs/benchmark/0.2.25/spec.toml) | 7 | 0 | Independent expectations and executable evidence for selected workloads |
| [benchmark-linter@0.3.1](../../../../projects/ryo/tastemaker/specs/benchmark-linter/0.3.1/spec.toml) | 276 | 0 | Independent expectations and executable evidence for selected workloads |
| [cli-crate@0.4.45](../../../../projects/ryo/tastemaker/specs/cli-crate/0.4.45/spec.toml) | 1 | 0 | Composition of the owning crate and its shared checks |
| [cli-targets@0.1.13](../../../../projects/ryo/tastemaker/specs/cli-targets/0.1.13/spec.toml) | 0 | 0 | Discover each CLI target and its required build declarations. |
| [collection-contracts@0.3.2](../../../../projects/ryo/tastemaker/specs/collection-contracts/0.3.2/spec.toml) | 0 | 0 | Independent expectations and executable evidence for selected workloads |
| [compile-fail-suite@0.1.1](../../../../projects/ryo/tastemaker/specs/compile-fail-suite/0.1.1/spec.toml) | 1 | 0 | Independent expectations and executable evidence for selected workloads |
| [contract@0.8.32](../../../../projects/ryo/tastemaker/specs/contract/0.8.32/spec.toml) | 17 | 6 | Construction, private implementation and proof for every discovered role |
| [domain-adapter-crate@0.4.50](../../../../projects/ryo/tastemaker/specs/domain-adapter-crate/0.4.50/spec.toml) | 1 | 0 | Composition of the owning crate and its shared checks |
| [domain-benchmarks@0.3.8](../../../../projects/ryo/tastemaker/specs/domain-benchmarks/0.3.8/spec.toml) | 15 | 0 | Independent expectations and executable evidence for selected workloads |
| [domain-crate@0.4.52](../../../../projects/ryo/tastemaker/specs/domain-crate/0.4.52/spec.toml) | 4 | 0 | Place catalog declarations and ordinary domain collections separately |
| [file-recognition@0.1.9](../../../../projects/ryo/tastemaker/specs/file-recognition/0.1.9/spec.toml) | 1 | 0 | Construction, private implementation and proof for every discovered role |
| [hex-replays@0.1.1](../../../../projects/ryo/tastemaker/specs/hex-replays/0.1.1/spec.toml) | 9 | 0 | Independent expectations and executable evidence for selected workloads |
| [injected-components@0.2.29](../../../../projects/ryo/tastemaker/specs/injected-components/0.2.29/spec.toml) | 1 | 0 | Checks or packaging without independent production construction |
| [kernel@0.1.40](../../../../projects/ryo/tastemaker/specs/kernel/0.1.40/spec.toml) | 0 | 0 | Discover domain and adapter packages under the kernel group. |
| [language@0.5.74](../../../../projects/ryo/tastemaker/specs/language/0.5.74/spec.toml) | 34 | 12 | Discover features and require their complete child roles |
| [language-contract@0.1.1](../../../../projects/ryo/tastemaker/specs/language-contract/0.1.1/spec.toml) | 0 | 0 | Keep language-interface contract imports explicit and isolated from providers |
| [language-crate@0.4.84](../../../../projects/ryo/tastemaker/specs/language-crate/0.4.84/spec.toml) | 2 | 0 | Composition of the owning crate and its shared checks |
| [manifest-domain@0.1.0](../../../../projects/ryo/tastemaker/specs/manifest-domain/0.1.0/spec.toml) | 1 | 0 | Keep manifest decoding and domain schemas scoped to their owning provider concept |
| [provider-adapter@0.1.5](../../../../projects/ryo/tastemaker/specs/provider-adapter/0.1.5/spec.toml) | 0 | 0 | Construction, private implementation and proof for every discovered role |
| [provider-fixtures@0.1.0](../../../../projects/ryo/tastemaker/specs/provider-fixtures/0.1.0/spec.toml) | 0 | 0 | Keep provider fixture registries, shared expectations and contract runners aligned |
| [provider-implementation@0.1.5](../../../../projects/ryo/tastemaker/specs/provider-implementation/0.1.5/spec.toml) | 4 | 0 | Require the factory, measured operations and shared behavioral test for every selected adapter. |
| [provider-imports@0.2.1](../../../../projects/ryo/tastemaker/specs/provider-imports/0.2.1/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [provider-item-units@0.2.1](../../../../projects/ryo/tastemaker/specs/provider-item-units/0.2.1/spec.toml) | 0 | 0 | Independent expectations and executable evidence for selected workloads |
| [provider-port@0.1.4](../../../../projects/ryo/tastemaker/specs/provider-port/0.1.4/spec.toml) | 4 | 0 | Require the port contract, factories and shared checks for its adapters. |
| [relation-catalog@0.1.5](../../../../projects/ryo/tastemaker/specs/relation-catalog/0.1.5/spec.toml) | 0 | 0 | Require a typed declaration, column names and independent row proof for every catalog entry |
| [relation-member@0.1.10](../../../../projects/ryo/tastemaker/specs/relation-member/0.1.10/spec.toml) | 1 | 0 | Discover each relation item and require its evidence. |
| [sdk-crate@0.4.44](../../../../projects/ryo/tastemaker/specs/sdk-crate/0.4.44/spec.toml) | 1 | 0 | Composition of the owning crate and its shared checks |
| [workflow-crate@0.4.52](../../../../projects/ryo/tastemaker/specs/workflow-crate/0.4.52/spec.toml) | 5 | 0 | Composition of the owning crate and its shared checks |
| [workspace@0.3.51](../../../../projects/ryo/tastemaker/specs/workspace/0.3.51/spec.toml) | 1 | 0 | Composition of the owning crate and its shared checks |

## Outstanding verification

The inventory still requires a removal proof for each activated obligation. In particular, test the module alongside the file, check that an empty test or replay cannot satisfy coverage, and check the actual generated CLI, SDK and full production provider. Review every remaining `dyn` suppression before claiming static dispatch. These are migration tasks, not additional configuration for a consumer.
