# Ryo crate designs

Each row is one design. Open its proposal for the scaffold command, directory tree, interfaces and verification status. Ryo registers the crate once in [tastemaker.toml](../../../../projects/ryo/tastemaker.toml). Tastemaker discovers the nested roles.

| Architecture spec | Ryo placement | Libraries | Proposal |
|---|---|---:|---|
| [nu-hex](../../../../tastemaker/specs/nu-hex) | [workflow-crate](../../../../projects/ryo/tastemaker/specs/workflow-crate) | 2 | [Workflow with inbound use cases, application, domain and outbound ports](workflow.md) |
| [domain](../../../../tastemaker/specs/domain) | [domain-crate](../../../../projects/ryo/tastemaker/specs/domain-crate) | 8 | [Domain services and collections](domain.md) |
| [domain-adapter](../../../../tastemaker/specs/domain-adapter) | [domain-adapter-crate](../../../../projects/ryo/tastemaker/specs/domain-adapter-crate) | 3 | [Contract implementations and storage](domain-adapter.md) |
| [language](../../../../projects/ryo/tastemaker/specs/language) | [language-crate](../../../../projects/ryo/tastemaker/specs/language-crate) | 9 | [Language providers](language.md) |
| [cli](../../../../tastemaker/specs/cli) | [cli-crate](../../../../projects/ryo/tastemaker/specs/cli-crate) | 1 | [CLI and commands](cli.md) |
| [sdk](../../../../tastemaker/specs/sdk) | [sdk-crate](../../../../projects/ryo/tastemaker/specs/sdk-crate) | 1 | [SDK and entries](sdk.md) |

The [inventory](inventory.md) counts findings in the 24 libraries. The [work queue](../PLAN.md#spec-work-queue) tracks local checks and remote results separately.
