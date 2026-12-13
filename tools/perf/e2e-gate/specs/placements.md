# Which roles own a factory?

This review covers the 47 spec versions in the [Ryo lock at the previous checkpoint](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker.lock). The six crate designs compose smaller reusable specs. Two versions of `concept` are active.

## One rule for construction

| Role | Required construction and boundary | Example |
|---|---|---|
| Library of any of the six designs | One public `src/factory.rs` with one `pub fn new`. Accept typed edge inputs. Return the public contract. | [Atlas](workflow.md#public-contract-and-construction) |
| Inbound use case | `use_cases/<operation>/factory.rs` returns the use case. Keep `use_case.rs` private. Only the inbound request, result and errors cross the crate boundary. | [Plan](workflow.md#returning-the-plan) |
| Application service | `application/<operation>/factory.rs` accepts its immediate collaborators. Hide `service.rs` and translate internal errors at the boundary. | [Weigh](workflow.md#computing-a-weight) |
| Outbound implementation | `outbound/<port>/adapters/<implementation>/factory.rs` returns the port. No additional selector on the port or its parent directory. | [Positional archive](workflow.md#what-each-component-constructs) |
| Domain service, domain adapter, nested service | Require a factory and test at every service directory. The service implements the owning contract. | [Ledger](domain.md#filled-example), [storage](domain-adapter.md#filled-example), [policy](domain.md#nested-services) |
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

## Audit of the previous definitions

The lock resolves **539 zero-minimum placements and 27 conditional placements**. A placement is a spec or template declaration, not a production component or a violation. In particular, 279 zero-minimum placements belong to the benchmark linter. A benchmark may lack a particular source or experiment. Once selected, its reference output, captured cases and verification remain required. The table inventories the declarations. It does not prove each condition is enforced.

| Spec at baseline | Zero minimum | Conditional | Review focus |
|---|---:|---:|---|
| [adapter@0.5.3](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/adapter/0.5.3/spec.toml) | 13 | 0 | Construction, private implementation and proof for every discovered role |
| [application-service@0.2.4](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/application-service/0.2.4/spec.toml) | 9 | 0 | Construction, private implementation and proof for every discovered role |
| [cli@0.15.5](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/cli/0.15.5/spec.toml) | 7 | 6 | Discover features and require their complete child roles |
| [collection@0.1.5](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/collection/0.1.5/spec.toml) | 5 | 0 | Discover features and require their complete child roles |
| [command@0.3.3](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/command/0.3.3/spec.toml) | 4 | 0 | Construction, private implementation and proof for every discovered role |
| [concept@0.2.7](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/concept/0.2.7/spec.toml) | 17 | 4 | Construction, private implementation and proof for every discovered role |
| [concept@0.3.7](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/concept/0.3.7/spec.toml) | 20 | 0 | Construction, private implementation and proof for every discovered role |
| [concept-checks@0.1.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/concept-checks/0.1.0/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [crate-factory@0.1.1](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/crate-factory/0.1.1/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [distribution@0.5.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/distribution/0.5.0/spec.toml) | 1 | 10 | Checks or packaging without independent production construction |
| [domain@0.4.5](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/domain/0.4.5/spec.toml) | 1 | 0 | Discover features and require their complete child roles |
| [domain-adapter@0.4.5](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/domain-adapter/0.4.5/spec.toml) | 1 | 0 | Discover features and require their complete child roles |
| [domain-collection@0.1.3](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/domain-collection/0.1.3/spec.toml) | 10 | 0 | Discover features and require their complete child roles |
| [entry@0.2.3](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/entry/0.2.3/spec.toml) | 7 | 0 | Construction, private implementation and proof for every discovered role |
| [idiomatic-project@0.4.1](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/idiomatic-project/0.4.1/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [idiomatic-rust@0.3.4](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/idiomatic-rust/0.3.4/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [item@0.1.3](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/item/0.1.3/spec.toml) | 4 | 0 | Construction, private implementation and proof for every discovered role |
| [nu-hex@0.7.5](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/nu-hex/0.7.5/spec.toml) | 12 | 1 | Discover features and require their complete child roles |
| [pipeline@0.1.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/pipeline/0.1.0/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [port@0.4.5](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/port/0.4.5/spec.toml) | 10 | 0 | Discover features and require their complete child roles |
| [provider-package@0.2.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/provider-package/0.2.0/spec.toml) | 13 | 1 | Composition of the owning crate and its shared checks |
| [rust-crate@0.2.1](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/rust-crate/0.2.1/spec.toml) | 23 | 2 | Composition of the owning crate and its shared checks |
| [rust-product@0.2.1](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/rust-product/0.2.1/spec.toml) | 1 | 0 | Composition of the owning crate and its shared checks |
| [sdk@0.3.6](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/sdk/0.3.6/spec.toml) | 9 | 0 | Discover features and require their complete child roles |
| [subconcept@0.1.3](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/subconcept/0.1.3/spec.toml) | 14 | 0 | Construction, private implementation and proof for every discovered role |
| [use-case@0.3.1](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tastemaker/specs/use-case/0.3.1/spec.toml) | 8 | 3 | Construction, private implementation and proof for every discovered role |
| [benchmark@0.2.14](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/benchmark/0.2.14/spec.toml) | 5 | 0 | Independent expectations and executable evidence for selected workloads |
| [benchmark-linter@0.3.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/benchmark-linter/0.3.0/spec.toml) | 279 | 0 | Independent expectations and executable evidence for selected workloads |
| [cli-crate@0.4.4](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/cli-crate/0.4.4/spec.toml) | 0 | 0 | Composition of the owning crate and its shared checks |
| [collection-contracts@0.3.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/collection-contracts/0.3.0/spec.toml) | 0 | 0 | Independent expectations and executable evidence for selected workloads |
| [compile-fail-suite@0.1.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/compile-fail-suite/0.1.0/spec.toml) | 1 | 0 | Independent expectations and executable evidence for selected workloads |
| [contract@0.8.11](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/contract/0.8.11/spec.toml) | 19 | 0 | Construction, private implementation and proof for every discovered role |
| [domain-adapter-crate@0.4.6](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/domain-adapter-crate/0.4.6/spec.toml) | 0 | 0 | Composition of the owning crate and its shared checks |
| [domain-benchmarks@0.3.3](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/domain-benchmarks/0.3.3/spec.toml) | 16 | 0 | Independent expectations and executable evidence for selected workloads |
| [domain-crate@0.4.6](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/domain-crate/0.4.6/spec.toml) | 1 | 0 | Composition of the owning crate and its shared checks |
| [file-recognition@0.1.2](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/file-recognition/0.1.2/spec.toml) | 1 | 0 | Construction, private implementation and proof for every discovered role |
| [hex-replays@0.1.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/hex-replays/0.1.0/spec.toml) | 5 | 0 | Independent expectations and executable evidence for selected workloads |
| [injected-components@0.2.1](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/injected-components/0.2.1/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [language@0.5.26](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/language/0.5.26/spec.toml) | 22 | 0 | Discover features and require their complete child roles |
| [language-crate@0.4.8](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/language-crate/0.4.8/spec.toml) | 0 | 0 | Composition of the owning crate and its shared checks |
| [provider-adapter@0.1.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/provider-adapter/0.1.0/spec.toml) | 0 | 0 | Construction, private implementation and proof for every discovered role |
| [provider-imports@0.2.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/provider-imports/0.2.0/spec.toml) | 0 | 0 | Checks or packaging without independent production construction |
| [provider-item-units@0.2.0](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/provider-item-units/0.2.0/spec.toml) | 0 | 0 | Independent expectations and executable evidence for selected workloads |
| [relation-catalog@0.1.1](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/relation-catalog/0.1.1/spec.toml) | 0 | 0 | Independent expectations and executable evidence for selected workloads |
| [sdk-crate@0.4.5](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/sdk-crate/0.4.5/spec.toml) | 0 | 0 | Composition of the owning crate and its shared checks |
| [workflow-crate@0.4.6](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/workflow-crate/0.4.6/spec.toml) | 0 | 0 | Composition of the owning crate and its shared checks |
| [workspace@0.3.9](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/projects/ryo/tastemaker/specs/workspace/0.3.9/spec.toml) | 1 | 0 | Composition of the owning crate and its shared checks |

## Outstanding verification

The inventory still requires a removal proof for each activated obligation. In particular, test the module alongside the file, check that an empty test or replay cannot satisfy coverage, and check the actual generated CLI, SDK and full production provider. Review every remaining `dyn` suppression before claiming static dispatch. These are migration tasks, not additional configuration for a consumer.
