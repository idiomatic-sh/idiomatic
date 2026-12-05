---
name: ryo-domain-ownership
description: Decide who owns data and operations when designing, refactoring, or reviewing Ryo domain crates and their callers.
---

# Ryo domain ownership

For each proposed operation, name the data it reads, the decision it makes, and the use case that needs that decision. Trace its callers in source. When a downstream crate is still on the release plan, distinguish its contract or fit probe from a current caller. Keep a workflow decision in the crate that performs the workflow. Sharing a data type across crates does not give every operation on that type the same owner.

For example, `ColumnIndex` represents ordered row postings. The table's row lookup concept owns the common lookup guarantee and its representation. An execute join owns its choice of probe side, which matches to keep, and what rows to emit. Putting all of these functions in a service named for `ColumnIndex` would still mix two responsibilities.

Create a concept directory when its responsibilities have a domain name. Give it only the role files it needs. Keep named records, scalars and transparent representation conversions in `types.rs`. Express domain operations as module functions in the owning service or schema. Keep trait methods required by an existing contract, including representation conversions. Start helpers private. Expose an operation across crates only when an actual caller or an explicit release contract needs that shared guarantee.

Run the placed Tastemaker checks for file roles, conversion bodies and inherent methods. During review, follow the call sites to judge whether the operation belongs here and whether its visibility matches those callers. A clean structure check cannot decide who owns a join.

[Domain roles and operation ownership](../../../crates/ryo/design/contracts/PATTERN.md#62-domain-roles-and-operation-ownership) · [Domain checks](../../../tastemaker/specs/domain/0.2.0/spec.toml) · [Concept file roles](../../../tastemaker/specs/concept/0.3.0/spec.toml)
